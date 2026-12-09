//! Executable discovery and version probing for coding-agent harnesses.
//!
//! Resolution order: explicit override -> caller-supplied environment override -> `PATH` ->
//! catalog well-known install locations -> bare command name.

use crate::catalog;
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Default timeout for probing `<program> --version`.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(30);

/// How long to keep draining stdout after a `--version` probe exits, in case a child process
/// inherited the pipe.
const DRAIN_AFTER_EXIT: Duration = Duration::from_secs(1);

/// Which source answered when resolving a harness executable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// An explicit override passed by the caller (e.g. `--<harness>-exe`).
    Override,
    /// A caller-specified environment variable override (e.g. `MUKADE_*_EXE`).
    Env,
    /// A matching file on `PATH`.
    Path,
    /// A well-known install location from the catalog.
    WellKnown,
    /// Nothing was found on disk: only the bare command name is available.
    Name,
}

/// Command name a default installation of `harness` puts on `PATH`, from the catalog.
#[must_use]
pub fn binary_name(harness: &str) -> Option<&'static str> {
    catalog::entry(harness).map(|entry| entry.binary.name.as_str())
}

/// Resolve the executable for `harness` along with the [`Source`] that answered.
///
/// `env_var` is the caller's optional override variable name (e.g. `Some("MUKADE_CLAUDE_EXE")`);
/// `None` skips the environment override step. Returns `None` if `harness` is not in Vago's
/// catalog.
#[must_use]
pub fn resolve_source(
    harness: &str,
    explicit: Option<&str>,
    env_var: Option<&str>,
) -> Option<(String, Source)> {
    let name = binary_name(harness)?;
    let env = env_var
        .and_then(|var| std::env::var(var).ok())
        .filter(|value| !value.is_empty());
    let well_known = catalog::binary_candidates(harness)
        .into_iter()
        .find(|path| path.is_file());
    Some(pick_source(explicit, env, on_path(name), well_known, name))
}

/// Deterministic variant of [`resolve_source`] that reads no process environment.
#[must_use]
pub fn resolve_source_with(
    harness: &str,
    explicit: Option<&str>,
    env: Option<String>,
    path_env: Option<&OsStr>,
    platform: &str,
    vars: &catalog::Vars,
) -> Option<(String, Source)> {
    let name = binary_name(harness)?;
    let env = env.filter(|value| !value.is_empty());
    let found_on_path = path_env.and_then(|path| on_path_in(name, path));
    let well_known = catalog::binary_candidates_with(harness, platform, vars)
        .into_iter()
        .find(|path| path.is_file());
    Some(pick_source(explicit, env, found_on_path, well_known, name))
}

/// Pure precedence rule for executable resolution: explicit override -> environment variable ->
/// `PATH` -> well-known install location -> bare command name.
#[must_use]
pub fn pick_source(
    explicit: Option<&str>,
    env: Option<String>,
    on_path: Option<PathBuf>,
    well_known: Option<PathBuf>,
    name: &str,
) -> (String, Source) {
    if let Some(path) = explicit.filter(|value| !value.is_empty()) {
        return (path.to_string(), Source::Override);
    }
    if let Some(value) = env.filter(|value| !value.is_empty()) {
        return (value, Source::Env);
    }
    if let Some(path) = on_path {
        return (path.to_string_lossy().into_owned(), Source::Path);
    }
    if let Some(path) = well_known {
        return (path.to_string_lossy().into_owned(), Source::WellKnown);
    }
    (name.to_string(), Source::Name)
}

/// Find `name` on the current process `PATH` as an absolute path.
///
/// On Windows, when `name` has no extension, tries each extension in `PATHEXT` so npm `.cmd`
/// launchers are found alongside `.exe` binaries.
#[must_use]
pub fn on_path(name: &str) -> Option<PathBuf> {
    on_path_in(name, &std::env::var_os("PATH")?)
}

/// Find `name` inside an explicit `PATH` value.
///
/// Empty and relative entries are skipped so a stray file in the current working directory is
/// never treated as an installed program.
#[must_use]
pub fn on_path_in(name: &str, path: &OsStr) -> Option<PathBuf> {
    let extensions = path_extensions(name);
    for dir in std::env::split_paths(path).filter(|dir| dir.is_absolute()) {
        for extension in &extensions {
            let candidate = dir.join(format!("{name}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn path_extensions(name: &str) -> Vec<String> {
    if cfg!(windows) && Path::new(name).extension().is_none() {
        let from_env: Vec<String> = std::env::var("PATHEXT")
            .map(|value| {
                value
                    .split(';')
                    .filter(|ext| !ext.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if from_env.is_empty() {
            vec![".EXE".into(), ".CMD".into(), ".BAT".into()]
        } else {
            from_env
        }
    } else {
        vec![String::new()]
    }
}

/// Return a spawnable program string for `Command::new`.
///
/// A bare name (single component, no extension) is resolved via [`on_path`] (`PATHEXT` included)
/// because `Command::new("pi")` on Windows only finds `.exe` and misses npm's `pi.cmd`.
#[must_use]
pub fn spawnable(program: &str) -> String {
    let path = Path::new(program);
    if path.components().count() == 1
        && path.extension().is_none()
        && let Some(found) = on_path(program)
    {
        return found.to_string_lossy().into_owned();
    }
    program.to_string()
}

/// Whether `program` is a Windows batch launcher (`.cmd` or `.bat`).
#[must_use]
pub fn is_batch(program: &str) -> bool {
    Path::new(program)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// Extract the first `x.y` or `x.y.z` numeric version token (with optional leading `v`) from
/// whitespace-separated text such as `codex-cli 0.164.0` or `v2.1.4`.
#[must_use]
pub fn first_version(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|token| {
        let token = token.trim_start_matches('v');
        let mut count = 0usize;
        let numeric = token.split('.').all(|part| {
            count += 1;
            !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
        });
        (numeric && count >= 2).then(|| token.to_string())
    })
}

/// Read the version of the npm package behind `program` from its `package.json`, without
/// spawning any subprocess.
///
/// Supports Windows npm `.cmd`/`.bat` shims referencing `node_modules/<pkg>` beside the shim,
/// and symlinks or binaries residing inside `node_modules/<pkg>` (scoped or unscoped).
#[must_use]
pub fn package_version(program: &Path) -> Option<String> {
    let dir = package_dir_of(program)?;
    let raw = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&raw).ok()?;
    // Only CLI packages that declare a `bin` entry qualify.
    manifest.get("bin")?;
    manifest.get("version")?.as_str().map(str::to_owned)
}

fn package_dir_of(program: &Path) -> Option<PathBuf> {
    if is_batch(&program.to_string_lossy()) {
        // `"%dp0%\node_modules\@scope\name\dist\cli.js" %*`, beside the shim.
        let text = std::fs::read_to_string(program).ok()?;
        let at = text.find("node_modules")? + "node_modules".len();
        let mut names = text[at..]
            .split(['\\', '/', '"', ' ', '\r', '\n'])
            .filter(|part| !part.is_empty());
        let first = names.next()?;
        if !is_safe_segment(first) {
            return None;
        }
        let mut dir = program.parent()?.join("node_modules").join(first);
        if first.starts_with('@') {
            let second = names.next()?;
            if !is_safe_segment(second) {
                return None;
            }
            dir = dir.join(second);
        }
        return in_node_modules(&dir).filter(|dir| dir.is_dir());
    }
    let real = std::fs::canonicalize(program).ok()?;
    real.ancestors()
        .skip(1)
        .take(8)
        .find_map(|dir| in_node_modules(dir).filter(|dir| dir.join("package.json").is_file()))
}

fn is_safe_segment(segment: &str) -> bool {
    let mut components = Path::new(segment).components();
    matches!(
        (components.next(), components.next()),
        (Some(std::path::Component::Normal(_)), None)
    )
}

fn in_node_modules(dir: &Path) -> Option<PathBuf> {
    let parent = dir.parent()?;
    let scoped = parent
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with('@'));
    let holder = if scoped { parent.parent()? } else { parent };
    (holder.file_name()? == "node_modules").then(|| dir.to_path_buf())
}

/// Probe `program --version` with the default [`VERSION_TIMEOUT`] and parse the first version
/// token from stdout.
#[must_use]
pub fn probe_version(program: &Path) -> Option<String> {
    probe_version_with_timeout(program, VERSION_TIMEOUT)
}

/// Probe `program --version` with an explicit deadline, killing the child if it does not finish
/// in time.
#[must_use]
pub fn probe_version_with_timeout(program: &Path, timeout: Duration) -> Option<String> {
    let mut command = Command::new(program);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Ok(cwd) = std::env::current_dir() {
        command.current_dir(cwd);
    }
    hide_console_window(&mut command);

    let mut child = command.spawn().ok()?;
    let stdout = child.stdout.take().map(drain_pipe);

    let deadline = Instant::now().checked_add(timeout);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if deadline.is_some_and(|limit| Instant::now() >= limit) {
                    kill_child(&mut child);
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                kill_child(&mut child);
                let _ = child.wait();
                break None;
            }
        }
    };

    let status = status?;
    if !status.success() {
        return None;
    }
    let bytes = stdout
        .map(|pipe| pipe.take(Instant::now() + DRAIN_AFTER_EXIT))
        .unwrap_or_default();
    first_version(&String::from_utf8_lossy(&bytes))
}

#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_command: &mut Command) {}

#[cfg(windows)]
fn kill_child(child: &mut Child) {
    // A Windows `.cmd` launcher runs under `cmd.exe`, so terminate its process tree first.
    let taskkill = std::env::var_os("SystemRoot")
        .map(|root| Path::new(&root).join("System32").join("taskkill.exe"))
        .unwrap_or_else(|| PathBuf::from("taskkill.exe"));
    let mut cmd = Command::new(taskkill);
    cmd.args(["/PID", &child.id().to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_console_window(&mut cmd);
    let _ = cmd.status();
    let _ = child.kill();
}

#[cfg(not(windows))]
fn kill_child(child: &mut Child) {
    let _ = child.kill();
}

struct DrainedPipe {
    bytes: Arc<Mutex<Vec<u8>>>,
    reader: std::thread::JoinHandle<()>,
}

fn drain_pipe(mut pipe: impl Read + Send + 'static) -> DrainedPipe {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&bytes);
    let reader = std::thread::spawn(move || {
        let mut chunk = [0u8; 4096];
        while let Ok(n) = pipe.read(&mut chunk) {
            if n == 0 {
                break;
            }
            sink.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .extend_from_slice(&chunk[..n]);
        }
    });
    DrainedPipe { bytes, reader }
}

impl DrainedPipe {
    fn take(self, deadline: Instant) -> Vec<u8> {
        while !self.reader.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.bytes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("vago-core-exe-{tag}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn join(&self, relative: impl AsRef<Path>) -> PathBuf {
            self.path.join(relative)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn write_script(dir: &Path, name: &str, unix_body: &str, windows_body: &str) -> PathBuf {
        if cfg!(windows) {
            let path = dir.join(format!("{name}.cmd"));
            std::fs::write(&path, windows_body).expect("write windows script");
            path
        } else {
            let path = dir.join(name);
            std::fs::write(&path, unix_body).expect("write unix script");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .expect("chmod script");
            }
            path
        }
    }

    #[test]
    fn binary_name_covers_known_harnesses_and_returns_none_for_unknown() {
        assert_eq!(binary_name("claude_code"), Some("claude"));
        assert_eq!(binary_name("codex"), Some("codex"));
        assert_eq!(binary_name("opencode"), Some("opencode"));
        assert_eq!(binary_name("pi"), Some("pi"));
        assert_eq!(binary_name("hermes"), Some("hermes"));
        assert_eq!(binary_name("deepseek_harness"), Some("dsh"));
        assert_eq!(binary_name("antigravity"), Some("agy"));
        assert_eq!(binary_name("unknown"), None);
    }

    #[test]
    fn is_batch_matches_cmd_and_bat_case_insensitively() {
        assert!(is_batch(r"C:\npm\pi.cmd"));
        assert!(is_batch("run.BAT"));
        assert!(!is_batch("pi"));
        assert!(!is_batch(r"C:\bin\pi.exe"));
    }

    #[test]
    fn first_version_parses_numeric_version_tokens() {
        assert_eq!(
            first_version("codex-cli 0.164.0").as_deref(),
            Some("0.164.0")
        );
        assert_eq!(first_version("opencode v2.4.2").as_deref(), Some("2.4.2"));
        assert_eq!(
            first_version("2.1.340 (Claude Code)").as_deref(),
            Some("2.1.340")
        );
        assert_eq!(first_version("tool 1.2").as_deref(), Some("1.2"));
        assert_eq!(first_version("no version here"), None);
        assert_eq!(first_version("just 42"), None);
    }

    #[test]
    fn pick_source_follows_exact_precedence() {
        let path = PathBuf::from("/on/path/pi");
        let well_known = PathBuf::from("/well/known/pi");
        assert_eq!(
            pick_source(
                Some("/mine/pi"),
                Some("/env/pi".into()),
                Some(path.clone()),
                Some(well_known.clone()),
                "pi",
            ),
            ("/mine/pi".to_string(), Source::Override)
        );
        assert_eq!(
            pick_source(
                Some(""),
                Some("/env/pi".into()),
                Some(path.clone()),
                Some(well_known.clone()),
                "pi",
            ),
            ("/env/pi".to_string(), Source::Env)
        );
        assert_eq!(
            pick_source(
                None,
                Some(String::new()),
                Some(path),
                Some(well_known.clone()),
                "pi",
            ),
            ("/on/path/pi".to_string(), Source::Path)
        );
        assert_eq!(
            pick_source(None, None, None, Some(well_known), "pi"),
            ("/well/known/pi".to_string(), Source::WellKnown)
        );
        assert_eq!(
            pick_source(None, None, None, None, "pi"),
            ("pi".to_string(), Source::Name)
        );
    }

    #[test]
    fn on_path_in_skips_empty_and_relative_entries() {
        let dir = TempDir::new("on-path");
        let launcher = dir.join(if cfg!(windows) {
            "fakeharness.cmd"
        } else {
            "fakeharness"
        });
        std::fs::write(&launcher, "").expect("write launcher");
        let path = std::env::join_paths([
            PathBuf::new(),
            PathBuf::from("relative"),
            dir.path().to_path_buf(),
        ])
        .expect("join paths");
        let found = on_path_in("fakeharness", &path).expect("absolute entry is searched");
        assert!(found.is_absolute(), "{found:?}");
        assert!(found.starts_with(dir.path()), "{found:?}");
        assert!(on_path_in("fakeharness", OsStr::new("")).is_none());
    }

    #[test]
    fn resolve_source_with_finds_well_known_location_from_catalog() {
        let dir = TempDir::new("resolve-well-known");
        let bin_dir = dir.join(".local").join("bin");
        std::fs::create_dir_all(&bin_dir).expect("create bin dir");
        let expected = bin_dir.join("claude");
        std::fs::write(&expected, "").expect("write fake claude");
        let vars = catalog::Vars {
            home: Some(dir.path().to_path_buf()),
            ..catalog::Vars::default()
        };
        let (found, source) = resolve_source_with(
            "claude_code",
            None,
            None,
            Some(OsStr::new("")),
            "linux",
            &vars,
        )
        .expect("known harness resolves");
        assert_eq!(PathBuf::from(found), expected);
        assert_eq!(source, Source::WellKnown);
        assert!(resolve_source_with("unknown", None, None, None, "linux", &vars).is_none());
    }

    #[test]
    fn package_version_reads_scoped_and_unscoped_cmd_shims() {
        let dir = TempDir::new("npm-cmd");
        let scoped = dir.join("node_modules").join("@scope").join("tool");
        std::fs::create_dir_all(&scoped).expect("create scoped package");
        std::fs::write(
            scoped.join("package.json"),
            r#"{"name":"@scope/tool","version":"9.8.7","bin":{"tool":"cli.js"}}"#,
        )
        .expect("write package.json");
        let shim = dir.join("tool.cmd");
        std::fs::write(
            &shim,
            "@ECHO off\r\nnode \"%dp0%\\node_modules\\@scope\\tool\\cli.js\" %*\r\n",
        )
        .expect("write shim");
        assert_eq!(package_version(&shim).as_deref(), Some("9.8.7"));

        let unscoped = dir.join("node_modules").join("plain");
        std::fs::create_dir_all(&unscoped).expect("create unscoped package");
        std::fs::write(
            unscoped.join("package.json"),
            r#"{"name":"plain","version":"1.2.3-rc.1","bin":"index.js"}"#,
        )
        .expect("write unscoped package.json");
        let plain_shim = dir.join("plain.cmd");
        std::fs::write(
            &plain_shim,
            "@ECHO off\r\nnode \"%dp0%\\node_modules\\plain\\index.js\" %*\r\n",
        )
        .expect("write plain shim");
        assert_eq!(package_version(&plain_shim).as_deref(), Some("1.2.3-rc.1"));
    }

    #[test]
    fn package_version_rejects_traversal_and_non_cli_packages() {
        let dir = TempDir::new("npm-reject");
        let bad_shim = dir.join("bad.cmd");
        std::fs::write(&bad_shim, r#"node "%dp0%\node_modules\..\secret\cli.js""#)
            .expect("write bad shim");
        assert_eq!(package_version(&bad_shim), None);

        let no_bin = dir.join("node_modules").join("library-only");
        std::fs::create_dir_all(&no_bin).expect("create lib dir");
        std::fs::write(
            no_bin.join("package.json"),
            r#"{"name":"library-only","version":"1.0.0"}"#,
        )
        .expect("write lib package.json");
        let lib_shim = dir.join("library-only.cmd");
        std::fs::write(
            &lib_shim,
            r#"node "%dp0%\node_modules\library-only\index.js""#,
        )
        .expect("write lib shim");
        assert_eq!(package_version(&lib_shim), None);
    }

    #[test]
    fn package_version_ignores_stray_package_json_outside_node_modules() {
        let dir = TempDir::new("stray-pkg");
        std::fs::write(
            dir.join("package.json"),
            r#"{"version":"0.0.1","bin":{"x":"y"}}"#,
        )
        .expect("write stray package.json");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).expect("create bin dir");
        let exe = bin.join("tool");
        std::fs::write(&exe, "binary").expect("write dummy exe");
        assert_eq!(package_version(&exe), None);
    }

    #[cfg(unix)]
    #[test]
    fn package_version_follows_unix_symlink_into_node_modules() {
        let dir = TempDir::new("npm-symlink");
        let pkg = dir.join("node_modules").join("@scope").join("agent");
        std::fs::create_dir_all(pkg.join("bin")).expect("create pkg bin");
        std::fs::write(
            pkg.join("package.json"),
            r#"{"name":"@scope/agent","version":"4.5.6","bin":{"agent":"bin/cli.js"}}"#,
        )
        .expect("write package.json");
        let target = pkg.join("bin").join("cli.js");
        std::fs::write(&target, "#!/usr/bin/env node\n").expect("write cli.js");
        let bin_dir = dir.join("bin");
        std::fs::create_dir_all(&bin_dir).expect("create bin");
        let link = bin_dir.join("agent");
        std::os::unix::fs::symlink(&target, &link).expect("create symlink");
        assert_eq!(package_version(&link).as_deref(), Some("4.5.6"));
    }

    #[test]
    fn probe_version_reads_stdout_and_handles_failure_and_timeout() {
        let dir = TempDir::new("probe");
        let ok = write_script(
            dir.path(),
            "ok-tool",
            "#!/bin/sh\necho 'faketool 3.4.5'\n",
            "@echo off\r\necho faketool 3.4.5\r\n",
        );
        assert_eq!(probe_version(&ok).as_deref(), Some("3.4.5"));

        let fail = write_script(
            dir.path(),
            "fail-tool",
            "#!/bin/sh\necho 'faketool 3.4.5'\nexit 1\n",
            "@echo off\r\necho faketool 3.4.5\r\nexit /b 1\r\n",
        );
        assert_eq!(probe_version(&fail), None);

        let missing = dir.join("does-not-exist");
        assert_eq!(probe_version(&missing), None);

        let slow = write_script(
            dir.path(),
            "slow-tool",
            "#!/bin/sh\nexec sleep 30\n",
            "@echo off\r\nping -n 30 127.0.0.1 >nul\r\necho faketool 9.9.9\r\n",
        );
        let started = Instant::now();
        assert_eq!(
            probe_version_with_timeout(&slow, Duration::from_millis(200)),
            None
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "timed-out probe must return promptly"
        );
    }
}
