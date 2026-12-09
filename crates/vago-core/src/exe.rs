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

/// Maximum stdout bytes retained from `<program> --version`; excess bytes are drained and
/// discarded so noisy binaries cannot exhaust memory or stall on a full pipe.
const MAX_VERSION_OUTPUT: usize = 64 * 1024;

/// Default Windows executable extensions used when `PATHEXT` is absent or in deterministic lookups.
const DEFAULT_WINDOWS_PATHEXT: &[&str] = &[".EXE", ".CMD", ".BAT"];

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
        .and_then(std::env::var_os)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string_lossy().into_owned());
    let well_known = catalog::binary_candidates(harness)
        .into_iter()
        .find(|path| path.is_file());
    Some(pick_source(explicit, env, on_path(name), well_known, name))
}

/// Deterministic variant of [`resolve_source`] that reads no process environment.
///
/// When `platform` is `"windows"` and the catalog binary name has no extension, searches using
/// the default Windows extensions (`.EXE`, `.CMD`, `.BAT`) without reading `PATHEXT`.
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
    let extensions: &[&str] = if platform == "windows" && Path::new(name).extension().is_none() {
        DEFAULT_WINDOWS_PATHEXT
    } else {
        &[""]
    };
    let found_on_path = path_env.and_then(|path| on_path_with_extensions(name, path, extensions));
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

/// Find `name` inside an explicit `PATH` value using the host platform's executable extensions
/// (`PATHEXT` on Windows when `name` has no extension).
///
/// Empty and relative `PATH` entries are skipped so a stray file in the current working directory
/// is never treated as an installed program. Names containing path separators or traversal
/// segments return `None`.
#[must_use]
pub fn on_path_in(name: &str, path: &OsStr) -> Option<PathBuf> {
    let owned = path_extensions_from_env(name);
    let extensions: Vec<&str> = owned.iter().map(String::as_str).collect();
    on_path_with_extensions(name, path, &extensions)
}

/// Deterministic variant of [`on_path_in`] that reads no process environment and tries only the
/// caller-supplied `extensions`.
#[must_use]
pub fn on_path_with_extensions(name: &str, path: &OsStr, extensions: &[&str]) -> Option<PathBuf> {
    on_path_all_with_extensions(name, path, extensions)
        .into_iter()
        .next()
}

/// Find every matching executable for `name` inside `path` in `PATH` order (`where.exe` /
/// `which -a` semantics), using the host platform's executable extensions.
#[must_use]
pub fn on_path_all_in(name: &str, path: &OsStr) -> Vec<PathBuf> {
    let owned = path_extensions_from_env(name);
    let extensions: Vec<&str> = owned.iter().map(String::as_str).collect();
    on_path_all_with_extensions(name, path, &extensions)
}

/// Deterministic variant of [`on_path_all_in`] that reads no process environment and tries only
/// the caller-supplied `extensions`.
#[must_use]
pub fn on_path_all_with_extensions(name: &str, path: &OsStr, extensions: &[&str]) -> Vec<PathBuf> {
    if !is_safe_segment(name) || extensions.is_empty() {
        return Vec::new();
    }
    let filenames: Vec<String> = extensions
        .iter()
        .map(|extension| format!("{name}{extension}"))
        .collect();
    let mut found = Vec::new();
    for dir in std::env::split_paths(path).filter(|dir| dir.is_absolute()) {
        for filename in &filenames {
            let candidate = dir.join(filename);
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found
}

/// Default executable extensions for `name` on `platform` without reading process environment.
#[must_use]
pub fn default_extensions_on(name: &str, platform: &str) -> &'static [&'static str] {
    if platform == "windows" && Path::new(name).extension().is_none() {
        DEFAULT_WINDOWS_PATHEXT
    } else {
        &[""]
    }
}

fn path_extensions_from_env(name: &str) -> Vec<String> {
    if cfg!(windows) && Path::new(name).extension().is_none() {
        let from_env: Vec<String> = std::env::var_os("PATHEXT")
            .map(|value| {
                value
                    .to_string_lossy()
                    .split(';')
                    .filter(|ext| !ext.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if from_env.is_empty() {
            DEFAULT_WINDOWS_PATHEXT
                .iter()
                .map(|ext| (*ext).to_string())
                .collect()
        } else {
            from_env
        }
    } else {
        vec![String::new()]
    }
}

/// Deterministic variant of [`spawnable`] resolving a bare name against an explicit `PATH` value.
#[must_use]
pub fn spawnable_in(program: &str, path: &OsStr) -> String {
    let candidate = Path::new(program);
    if candidate.components().count() == 1
        && candidate.extension().is_none()
        && let Some(found) = on_path_in(program, path)
    {
        return found.to_string_lossy().into_owned();
    }
    program.to_string()
}

/// Return a spawnable program string for `Command::new`.
///
/// A bare name (single component, no extension) is resolved via [`on_path`] (`PATHEXT` included)
/// because `Command::new("pi")` on Windows only finds `.exe` and misses npm's `pi.cmd`.
#[must_use]
pub fn spawnable(program: &str) -> String {
    match std::env::var_os("PATH") {
        Some(path) => spawnable_in(program, &path),
        None => program.to_string(),
    }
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

/// Metadata read from an npm CLI package's `package.json` without spawning any subprocess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageInfo {
    /// Package name (e.g. `"@anthropic-ai/claude-code"`), when declared.
    pub name: Option<String>,
    /// Package version string.
    pub version: String,
    /// Canonical directory holding `package.json`.
    pub dir: PathBuf,
}

/// Read package name, version, and directory for an npm CLI executable without spawning a process.
#[must_use]
pub fn package_info(program: &Path) -> Option<PackageInfo> {
    let dir = package_dir_of(program)?;
    let raw = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_str(&raw).ok()?;
    // Only CLI packages that declare a `bin` entry qualify.
    manifest.get("bin")?;
    let version = manifest.get("version")?.as_str()?.to_owned();
    let name = manifest
        .get("name")
        .and_then(|value| value.as_str())
        .map(str::to_owned);
    Some(PackageInfo { name, version, dir })
}

/// Read the version of the npm package behind `program` from its `package.json`, without
/// spawning any subprocess.
///
/// Supports Windows npm `.cmd`/`.bat` shims referencing `node_modules/<pkg>` beside the shim,
/// and symlinks or binaries residing inside `node_modules/<pkg>` (scoped or unscoped).
/// On Windows, pass a bare command name through [`spawnable`] first so `.cmd`/`.bat` shims are
/// resolved to their file path on disk.
#[must_use]
pub fn package_version(program: &Path) -> Option<String> {
    package_info(program).map(|info| info.version)
}

fn package_dir_of(program: &Path) -> Option<PathBuf> {
    let real = std::fs::canonicalize(program).ok()?;
    if is_batch(&real.to_string_lossy()) {
        // `"%dp0%\node_modules\@scope\name\dist\cli.js" %*`, beside the shim.
        let text = std::fs::read_to_string(&real).ok()?;
        let tail = find_node_modules_tail(&text)?;
        let mut names = tail
            .split(['\\', '/', '"', ' ', '\r', '\n'])
            .filter(|part| !part.is_empty());
        let first = names.next()?;
        if !is_safe_segment(first) {
            return None;
        }
        let mut dir = real.parent()?.join("node_modules").join(first);
        if first.starts_with('@') {
            let second = names.next()?;
            if !is_safe_segment(second) {
                return None;
            }
            dir = dir.join(second);
        }
        let canonical_dir = std::fs::canonicalize(&dir).ok()?;
        return in_node_modules(&canonical_dir).filter(|dir| dir.is_dir());
    }
    real.ancestors()
        .skip(1)
        .take(8)
        .find_map(|dir| in_node_modules(dir).filter(|dir| dir.join("package.json").is_file()))
}

fn find_node_modules_tail(text: &str) -> Option<&str> {
    const NEEDLE: &str = "node_modules";
    let mut offset = 0;
    while let Some(rel) = text[offset..].find(NEEDLE) {
        let start = offset + rel;
        let end = start + NEEDLE.len();
        let valid_before = start == 0
            || matches!(
                text.as_bytes()[start - 1],
                b'\\' | b'/' | b'"' | b'\'' | b' ' | b'\t' | b'\r' | b'\n'
            );
        let valid_after = text
            .as_bytes()
            .get(end)
            .is_some_and(|byte| matches!(*byte, b'\\' | b'/'));
        if valid_before && valid_after {
            return Some(&text[end + 1..]);
        }
        offset = end;
    }
    None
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
///
/// On Windows, pass a bare command name through [`spawnable`] first so `.cmd`/`.bat` shims are
/// resolved.
#[must_use]
pub fn probe_version(program: &Path) -> Option<String> {
    probe_version_with_timeout(program, VERSION_TIMEOUT)
}

/// Result of probing `<program> --version` with an optional copy-specific environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionProbe {
    /// Parsed version token when the command exited cleanly and printed one.
    pub version: Option<String>,
    /// True when the executable exited cleanly (`status.success()`).
    pub succeeded: bool,
    /// True when output indicates an uninitialized npm placeholder (e.g. Claude Code on npm 12).
    pub placeholder: bool,
}

/// Probe `program --version` with an explicit deadline, killing the child if it does not finish
/// in time.
///
/// On Windows, pass a bare command name through [`spawnable`] first so `.cmd`/`.bat` shims are
/// resolved. A `timeout` that overflows [`Instant`] (such as [`Duration::MAX`]) waits without a
/// deadline.
#[must_use]
pub fn probe_version_with_timeout(program: &Path, timeout: Duration) -> Option<String> {
    probe_version_with_env(program, &[], timeout).version
}

/// Probe `program --version` with explicit environment variables (such as the copy's resolved
/// home variables, so tools like OpenCode log into their own home) and a deadline.
#[must_use]
pub fn probe_version_with_env(
    program: &Path,
    env: &[(String, String)],
    timeout: Duration,
) -> VersionProbe {
    let mut command = Command::new(program);
    command
        .arg("--version")
        .envs(env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Ok(cwd) = std::env::current_dir() {
        command.current_dir(cwd);
    }
    hide_console_window(&mut command);

    let deadline = Instant::now().checked_add(timeout);
    let Ok(mut child) = retry_executable_busy(|| command.spawn(), deadline) else {
        return VersionProbe {
            version: None,
            succeeded: false,
            placeholder: false,
        };
    };
    let stdout = child.stdout.take().map(drain_pipe);
    let stderr = child.stderr.take().map(drain_pipe);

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

    let drain_limit = Instant::now() + DRAIN_AFTER_EXIT;
    let out_bytes = stdout
        .map(|pipe| pipe.take(drain_limit))
        .unwrap_or_default();
    let err_bytes = stderr
        .map(|pipe| pipe.take(drain_limit))
        .unwrap_or_default();
    let out_text = String::from_utf8_lossy(&out_bytes);
    let err_text = String::from_utf8_lossy(&err_bytes);
    let placeholder = is_placeholder_output(&out_text) || is_placeholder_output(&err_text);

    let Some(status) = status else {
        return VersionProbe {
            version: None,
            succeeded: false,
            placeholder,
        };
    };
    if !status.success() {
        return VersionProbe {
            version: None,
            succeeded: false,
            placeholder,
        };
    }
    let version = if placeholder {
        None
    } else {
        first_version(&out_text).or_else(|| first_version(&err_text))
    };
    VersionProbe {
        version,
        succeeded: !placeholder,
        placeholder,
    }
}

const MAX_BUSY_ATTEMPTS: usize = 8;

/// Retry a spawn when Linux returns `ETXTBSY` (`ExecutableFileBusy`) while another thread is
/// mid-`fork`/`exec` after writing an executable file.
fn retry_executable_busy<T>(
    mut op: impl FnMut() -> std::io::Result<T>,
    deadline: Option<Instant>,
) -> std::io::Result<T> {
    const BACKOFF: Duration = Duration::from_millis(10);
    let mut attempts = 0;
    loop {
        match op() {
            Err(err)
                if err.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && attempts + 1 < MAX_BUSY_ATTEMPTS
                    && deadline.is_none_or(|limit| Instant::now() < limit) =>
            {
                attempts += 1;
                std::thread::sleep(BACKOFF);
            }
            result => return result,
        }
    }
}

fn is_placeholder_output(text: &str) -> bool {
    text.to_ascii_lowercase()
        .contains("native binary not installed")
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
    // A Windows `.cmd` launcher runs under `cmd.exe`, so terminate its process tree first,
    // bounding how long we wait on `taskkill.exe` so cleanup cannot block indefinitely.
    const TASKKILL_TIMEOUT: Duration = Duration::from_secs(5);
    let taskkill = std::env::var_os("SystemRoot")
        .map(|root| Path::new(&root).join("System32").join("taskkill.exe"))
        .unwrap_or_else(|| PathBuf::from("taskkill.exe"));
    let mut cmd = Command::new(taskkill);
    cmd.args(["/PID", &child.id().to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_console_window(&mut cmd);
    if let Ok(mut killer) = cmd.spawn() {
        let deadline = Instant::now() + TASKKILL_TIMEOUT;
        loop {
            match killer.try_wait() {
                Ok(Some(_)) | Err(_) => break,
                Ok(None) if Instant::now() >= deadline => {
                    let _ = killer.kill();
                    let _ = killer.wait();
                    break;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
    let _ = child.kill();
}

#[cfg(not(windows))]
fn kill_child(child: &mut Child) {
    // shortcut: kills only the direct child without libc process-group signals; upgrade if
    // non-exec shell wrappers leave hanging grandchildren on Unix.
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
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let mut guard = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                    let remaining = MAX_VERSION_OUTPUT.saturating_sub(guard.len());
                    if remaining > 0 {
                        guard.extend_from_slice(&chunk[..n.min(remaining)]);
                    }
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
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

    #[test]
    fn on_path_in_rejects_traversal_and_path_separators() {
        let dir = TempDir::new("on-path-reject");
        let path = std::env::join_paths([dir.path()]).expect("join path");
        assert!(on_path_in("../fake", &path).is_none());
        assert!(on_path_in("sub/fake", &path).is_none());
        assert!(on_path_in(".", &path).is_none());
        assert!(on_path_in("", &path).is_none());
    }

    #[test]
    fn resolve_source_with_enforces_precedence_on_disk_and_windows_extensions() {
        let dir = TempDir::new("resolve-precedence");
        let path_dir = dir.join("path-bin");
        let well_known_dir = dir.join("home").join(".local").join("bin");
        std::fs::create_dir_all(&path_dir).expect("create path dir");
        std::fs::create_dir_all(&well_known_dir).expect("create well-known dir");
        let on_path_bin = path_dir.join("claude");
        let well_known_bin = well_known_dir.join("claude");
        std::fs::write(&on_path_bin, "").expect("write path bin");
        std::fs::write(&well_known_bin, "").expect("write well-known bin");

        let vars = catalog::Vars {
            home: Some(dir.join("home")),
            ..catalog::Vars::default()
        };
        let path_env = std::env::join_paths([&path_dir]).expect("join path");

        // PATH beats WellKnown when both exist on disk.
        let (found, source) = resolve_source_with(
            "claude_code",
            None,
            None,
            Some(path_env.as_os_str()),
            "linux",
            &vars,
        )
        .expect("resolve path over well-known");
        assert_eq!(PathBuf::from(found), on_path_bin);
        assert_eq!(source, Source::Path);

        // Empty env falls through to PATH; non-empty env wins over PATH.
        let (found, source) = resolve_source_with(
            "claude_code",
            None,
            Some(String::new()),
            Some(path_env.as_os_str()),
            "linux",
            &vars,
        )
        .expect("empty env falls through");
        assert_eq!(PathBuf::from(found), on_path_bin);
        assert_eq!(source, Source::Path);

        let (found, source) = resolve_source_with(
            "claude_code",
            None,
            Some("/env/claude".into()),
            Some(path_env.as_os_str()),
            "linux",
            &vars,
        )
        .expect("env wins over path");
        assert_eq!(found, "/env/claude");
        assert_eq!(source, Source::Env);

        let (found, source) = resolve_source_with(
            "claude_code",
            Some("/flag/claude"),
            Some("/env/claude".into()),
            Some(path_env.as_os_str()),
            "linux",
            &vars,
        )
        .expect("override wins over env");
        assert_eq!(found, "/flag/claude");
        assert_eq!(source, Source::Override);

        // Nothing on disk falls back to bare command name.
        let (found, source) = resolve_source_with(
            "claude_code",
            None,
            None,
            Some(OsStr::new("")),
            "linux",
            &catalog::Vars::default(),
        )
        .expect("fallback to bare name");
        assert_eq!(found, "claude");
        assert_eq!(source, Source::Name);

        // Windows resolution uses default extensions deterministically without reading PATHEXT.
        let win_path_dir = dir.join("win-bin");
        std::fs::create_dir_all(&win_path_dir).expect("create win path dir");
        let win_cmd = win_path_dir.join("claude.CMD");
        std::fs::write(&win_cmd, "").expect("write win cmd");
        let win_path_env = std::env::join_paths([&win_path_dir]).expect("join win path");
        let (found, source) = resolve_source_with(
            "claude_code",
            None,
            None,
            Some(win_path_env.as_os_str()),
            "windows",
            &catalog::Vars::default(),
        )
        .expect("windows path resolves .CMD");
        assert_eq!(PathBuf::from(found), win_cmd);
        assert_eq!(source, Source::Path);
    }

    #[test]
    fn spawnable_in_resolves_bare_names_and_preserves_qualified_or_extensioned() {
        let dir = TempDir::new("spawnable");
        let launcher = dir.join(if cfg!(windows) {
            "mytool.CMD"
        } else {
            "mytool"
        });
        std::fs::write(&launcher, "").expect("write mytool");
        let path_env = std::env::join_paths([dir.path()]).expect("join path");

        let resolved = spawnable_in("mytool", &path_env);
        assert_eq!(PathBuf::from(&resolved), launcher);
        assert_eq!(spawnable_in("missingtool", &path_env), "missingtool");
        assert_eq!(spawnable_in("dir/mytool", &path_env), "dir/mytool");
        assert_eq!(spawnable_in("mytool.exe", &path_env), "mytool.exe");
        assert_eq!(spawnable_in("", &path_env), "");
    }

    #[test]
    fn package_version_handles_scoped_traversal_substrings_direct_binaries_and_bad_json() {
        let dir = TempDir::new("npm-edge");

        // Second-segment traversal inside a scoped shim is rejected.
        let escape = dir.join("node_modules").join("escape");
        std::fs::create_dir_all(&escape).expect("create escape dir");
        std::fs::write(
            escape.join("package.json"),
            r#"{"name":"escape","version":"1.0.0","bin":"cli.js"}"#,
        )
        .expect("write escape package.json");
        let scoped_bad = dir.join("scoped-bad.cmd");
        std::fs::write(
            &scoped_bad,
            r#"node "%dp0%\node_modules\@scope\..\escape\cli.js""#,
        )
        .expect("write scoped-bad shim");
        assert_eq!(package_version(&scoped_bad), None);

        // Substring `my_node_modules_dir` alone does not match, and before a real path is skipped.
        let fake_only = dir.join("fake-only.cmd");
        std::fs::write(&fake_only, "set my_node_modules_dir=escape\r\n").expect("write fake-only");
        assert_eq!(package_version(&fake_only), None);

        let after_comment = dir.join("after-comment.cmd");
        std::fs::write(
            &after_comment,
            "rem my_node_modules_dir\r\nnode \"%dp0%\\node_modules\\escape\\cli.js\" %*\r\n",
        )
        .expect("write after-comment");
        assert_eq!(package_version(&after_comment).as_deref(), Some("1.0.0"));

        // Direct non-symlink binary inside node_modules/@scope/pkg/bin/exe.
        let claude_bin = dir
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code")
            .join("bin");
        std::fs::create_dir_all(&claude_bin).expect("create claude bin");
        std::fs::write(
            claude_bin
                .parent()
                .expect("pkg root")
                .join("package.json"),
            r#"{"name":"@anthropic-ai/claude-code","version":"2.1.340","bin":{"claude":"bin/claude.exe"}}"#,
        )
        .expect("write claude package.json");
        let claude_exe = claude_bin.join("claude.exe");
        std::fs::write(&claude_exe, "native binary").expect("write claude.exe");
        assert_eq!(package_version(&claude_exe).as_deref(), Some("2.1.340"));

        // Malformed JSON and non-string version return None.
        let bad_json_pkg = dir.join("node_modules").join("bad-json");
        std::fs::create_dir_all(&bad_json_pkg).expect("create bad-json");
        std::fs::write(bad_json_pkg.join("package.json"), "{not valid json")
            .expect("write bad json");
        let bad_json_shim = dir.join("bad-json.cmd");
        std::fs::write(
            &bad_json_shim,
            r#"node "%dp0%\node_modules\bad-json\cli.js""#,
        )
        .expect("write bad-json shim");
        assert_eq!(package_version(&bad_json_shim), None);

        let num_ver_pkg = dir.join("node_modules").join("num-ver");
        std::fs::create_dir_all(&num_ver_pkg).expect("create num-ver");
        std::fs::write(
            num_ver_pkg.join("package.json"),
            r#"{"name":"num-ver","version":123,"bin":"cli.js"}"#,
        )
        .expect("write num-ver json");
        let num_ver_shim = dir.join("num-ver.cmd");
        std::fs::write(&num_ver_shim, r#"node "%dp0%\node_modules\num-ver\cli.js""#)
            .expect("write num-ver shim");
        assert_eq!(package_version(&num_ver_shim), None);

        // Non-existent relative shim returns None cleanly.
        assert_eq!(
            package_version(Path::new("definitely-missing-vago-shim.cmd")),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn package_version_rejects_cmd_shim_symlink_escaping_node_modules() {
        let dir = TempDir::new("npm-escape-link");
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).expect("create outside");
        std::fs::write(
            outside.join("package.json"),
            r#"{"name":"outside","version":"6.6.6","bin":"cli.js"}"#,
        )
        .expect("write outside package.json");
        let nm = dir.join("node_modules");
        std::fs::create_dir_all(&nm).expect("create node_modules");
        std::os::unix::fs::symlink(&outside, nm.join("escaped")).expect("symlink outside");
        let shim = dir.join("escaped.cmd");
        std::fs::write(&shim, r#"node "%dp0%\node_modules\escaped\cli.js""#)
            .expect("write escaped shim");
        assert_eq!(package_version(&shim), None);
    }

    #[test]
    fn drain_pipe_retries_interrupted_and_caps_output_while_draining() {
        struct FlakyReader {
            interrupted_once: bool,
            payload: &'static [u8],
            pos: usize,
        }

        impl Read for FlakyReader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if !self.interrupted_once {
                    self.interrupted_once = true;
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "simulated EINTR",
                    ));
                }
                let rem = &self.payload[self.pos..];
                if rem.is_empty() {
                    return Ok(0);
                }
                let n = rem.len().min(buf.len());
                buf[..n].copy_from_slice(&rem[..n]);
                self.pos += n;
                Ok(n)
            }
        }

        let pipe = drain_pipe(FlakyReader {
            interrupted_once: false,
            payload: b"tool v4.2.0\n",
            pos: 0,
        });
        let out = pipe.take(Instant::now() + Duration::from_secs(2));
        assert_eq!(out, b"tool v4.2.0\n");

        struct LargeReader {
            remaining: Arc<std::sync::atomic::AtomicUsize>,
        }

        impl Read for LargeReader {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                let left = self.remaining.load(Ordering::Relaxed);
                if left == 0 {
                    return Ok(0);
                }
                let n = left.min(buf.len());
                buf[..n].fill(b'x');
                self.remaining.fetch_sub(n, Ordering::Relaxed);
                Ok(n)
            }
        }

        let remaining = Arc::new(std::sync::atomic::AtomicUsize::new(
            MAX_VERSION_OUTPUT + 32_768,
        ));
        let pipe = drain_pipe(LargeReader {
            remaining: Arc::clone(&remaining),
        });
        let out = pipe.take(Instant::now() + Duration::from_secs(2));
        assert_eq!(out.len(), MAX_VERSION_OUTPUT);
        assert_eq!(remaining.load(Ordering::Relaxed), 0);
    }

    #[cfg(unix)]
    #[test]
    fn probe_version_does_not_hang_when_grandchild_keeps_stdout_open() {
        let dir = TempDir::new("probe-open-pipe");
        let script = write_script(
            dir.path(),
            "open-pipe",
            "#!/bin/sh\necho 'faketool 1.2.3'\n(sleep 4) &\nexit 0\n",
            "@echo off\r\necho faketool 1.2.3\r\n",
        );
        let started = Instant::now();
        assert_eq!(
            probe_version_with_timeout(&script, Duration::from_secs(5)).as_deref(),
            Some("1.2.3")
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "probe must return after DRAIN_AFTER_EXIT instead of waiting for grandchild"
        );
    }

    #[test]
    fn retry_executable_busy_retries_busy_and_stops_on_other_errors_or_deadline() {
        let mut calls = 0;
        let ok = retry_executable_busy(
            || {
                calls += 1;
                if calls < 3 {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::ExecutableFileBusy,
                        "busy",
                    ))
                } else {
                    Ok("spawned")
                }
            },
            Some(Instant::now() + Duration::from_secs(1)),
        );
        assert_eq!(ok.expect("recovers after transient ETXTBSY"), "spawned");
        assert_eq!(calls, 3);

        let mut other_calls = 0;
        let not_found: std::io::Result<()> = retry_executable_busy(
            || {
                other_calls += 1;
                Err(std::io::Error::new(std::io::ErrorKind::NotFound, "missing"))
            },
            Some(Instant::now() + Duration::from_secs(1)),
        );
        assert_eq!(
            not_found.expect_err("non-busy error fails fast").kind(),
            std::io::ErrorKind::NotFound
        );
        assert_eq!(other_calls, 1);

        let mut expired_calls = 0;
        let expired: std::io::Result<()> = retry_executable_busy(
            || {
                expired_calls += 1;
                Err(std::io::Error::new(
                    std::io::ErrorKind::ExecutableFileBusy,
                    "busy",
                ))
            },
            Some(Instant::now()),
        );
        assert_eq!(
            expired.expect_err("expired deadline does not retry").kind(),
            std::io::ErrorKind::ExecutableFileBusy
        );
        assert_eq!(expired_calls, 1);

        let mut exhausted_calls = 0;
        let exhausted: std::io::Result<()> = retry_executable_busy(
            || {
                exhausted_calls += 1;
                Err(std::io::Error::new(
                    std::io::ErrorKind::ExecutableFileBusy,
                    "busy",
                ))
            },
            None,
        );
        assert_eq!(
            exhausted.expect_err("stops after max busy attempts").kind(),
            std::io::ErrorKind::ExecutableFileBusy
        );
        assert_eq!(exhausted_calls, MAX_BUSY_ATTEMPTS);
    }
}
