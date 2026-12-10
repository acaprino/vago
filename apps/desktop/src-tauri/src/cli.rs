//! Bridge to the `vago` command line beside `vago-ui`.
//!
//! The desktop window links nothing of `vago-core` or `vago`: every read and operation goes
//! through the `vago` executable packaged beside it (or named by `VAGO_CLI` during development).

#[cfg(windows)]
#[path = "../../../../crates/vago-core/src/windows_job.rs"]
mod windows_job;

use crate::error::{CmdError, CmdResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Environment variable overriding the `vago` CLI path during development.
pub const VARIABLE: &str = "VAGO_CLI";

/// Maximum wait for a fast CLI probe (`vago --identity`).
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum wait for a local read-only CLI command (`list`, `describe`, `scan`).
pub const READ_TIMEOUT: Duration = Duration::from_secs(45);

/// Maximum wait for a CLI command that checks remote version feeds (`list --check-updates`).
pub const NETWORK_TIMEOUT: Duration = Duration::from_secs(60);

/// Maximum bytes retained from CLI stdout before refusing runaway output (8 MiB).
const MAX_STDOUT_BYTES: usize = 8 * 1024 * 1024;
/// Maximum bytes retained from CLI stderr (64 KiB).
const MAX_STDERR_BYTES: usize = 64 * 1024;
/// How long to drain stdout/stderr after child exit so inherited grandchild pipes cannot block forever.
const DRAIN_AFTER_EXIT: Duration = Duration::from_secs(1);

const INSTALLATIONS_SCHEMA: &str = "vago.installations/1";
const DESCRIPTION_SCHEMA: &str = "vago.description/1";
const SCAN_SCHEMA: &str = "vago.scan/1";

/// Machine-readable identity returned by `vago --identity`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliIdentity {
    pub name: String,
    pub version: String,
    pub target: String,
}

/// Startup payload returned to the page after probing the CLI beside the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupInfo {
    pub cli_path: String,
    pub identity: CliIdentity,
}

/// File name of the `vago` command line on this platform.
pub fn executable_name() -> &'static str {
    if cfg!(windows) { "vago.exe" } else { "vago" }
}

/// Resolved CLI invocation (program path, arguments, and optional environment overrides).
#[derive(Debug, Clone)]
pub struct Launcher {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
}

struct CapturedPipe {
    bytes: Arc<Mutex<Vec<u8>>>,
    truncated: Arc<Mutex<bool>>,
    reader: std::thread::JoinHandle<()>,
}

impl CapturedPipe {
    fn spawn(mut pipe: impl Read + Send + 'static, max_bytes: usize) -> Self {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let truncated = Arc::new(Mutex::new(false));
        let sink = Arc::clone(&bytes);
        let trunc_flag = Arc::clone(&truncated);
        let reader = std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let mut guard = sink.lock().unwrap_or_else(|p| p.into_inner());
                        let rem = max_bytes.saturating_sub(guard.len());
                        if rem > 0 {
                            guard.extend_from_slice(&chunk[..n.min(rem)]);
                        }
                        if n > rem {
                            *trunc_flag.lock().unwrap_or_else(|p| p.into_inner()) = true;
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        Self {
            bytes,
            truncated,
            reader,
        }
    }

    fn take(self, deadline: Instant) -> (Vec<u8>, bool) {
        while !self.reader.is_finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let data = self.bytes.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let truncated = *self.truncated.lock().unwrap_or_else(|p| p.into_inner());
        (data, truncated)
    }
}

fn kill_child_tree(child: &mut Child) {
    #[cfg(unix)]
    kill_group(child.id());
    let _ = child.kill();
}

#[cfg(unix)]
fn kill_group(pid: u32) {
    if let Ok(group) = i32::try_from(pid) {
        // The spawned command has a private group, including shell wrappers and pipe holders.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
    }
}

impl Launcher {
    /// Locate `vago` from `VAGO_CLI`, or beside the running `vago-ui` binary, configured with `args`.
    pub fn beside_this_program(args: Vec<OsString>) -> CmdResult<Self> {
        let named = std::env::var_os(VARIABLE).filter(|value| !value.is_empty());
        let exe = std::env::current_exe().map_err(|error| {
            CmdError::failed(format!("could not locate this executable: {error}"), None)
        })?;
        Self::resolve(named.map(PathBuf::from), &exe, args)
    }

    /// Resolve `named` if given, otherwise `<exe_dir>/vago(.exe)`, refusing a missing file.
    pub fn resolve(named: Option<PathBuf>, exe: &Path, args: Vec<OsString>) -> CmdResult<Self> {
        let program = match named {
            Some(path) => path,
            None => exe.with_file_name(executable_name()),
        };
        if !program.is_file() {
            return Err(CmdError::not_found(format!(
                "{} is missing: the window works through the command line {}, which the release \
                 places beside it. Keep both programs in one folder, or point {VARIABLE} at a \
                 matching vago binary.",
                program.display(),
                executable_name(),
            )));
        }
        Ok(Self {
            program,
            args,
            env: Vec::new(),
        })
    }

    fn run(&self, timeout: Duration) -> CmdResult<String> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        let spawned = windows_job::Job::spawn(command);
        #[cfg(not(windows))]
        let spawned = command.spawn();
        let mut job = spawned.map_err(|error| {
            CmdError::failed(
                format!("{} did not start: {error}", self.program.display()),
                None,
            )
        })?;

        #[cfg(windows)]
        let child = job.leader();
        #[cfg(not(windows))]
        let child = &mut job;
        let Some(stdout_pipe) = child.stdout.take() else {
            kill_child_tree(child);
            let _ = child.wait();
            return Err(CmdError::failed("could not open CLI stdout pipe", None));
        };
        let Some(stderr_pipe) = child.stderr.take() else {
            kill_child_tree(child);
            let _ = child.wait();
            return Err(CmdError::failed("could not open CLI stderr pipe", None));
        };

        let out_pipe = CapturedPipe::spawn(stdout_pipe, MAX_STDOUT_BYTES);
        let err_pipe = CapturedPipe::spawn(stderr_pipe, MAX_STDERR_BYTES);

        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        kill_child_tree(child);
                        let _ = child.wait();
                        let drain = Instant::now() + DRAIN_AFTER_EXIT;
                        let _ = out_pipe.take(drain);
                        let _ = err_pipe.take(drain);
                        return Err(CmdError::failed(
                            format!(
                                "{} did not finish within {} s",
                                self.program.display(),
                                timeout.as_secs()
                            ),
                            None,
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(error) => {
                    kill_child_tree(child);
                    let _ = child.wait();
                    let drain = Instant::now() + DRAIN_AFTER_EXIT;
                    let _ = out_pipe.take(drain);
                    let _ = err_pipe.take(drain);
                    return Err(CmdError::failed(
                        format!("could not wait for {}: {error}", self.program.display()),
                        None,
                    ));
                }
            }
        };

        #[cfg(unix)]
        kill_group(child.id());
        #[cfg(windows)]
        drop(job);
        let drain_limit = Instant::now() + DRAIN_AFTER_EXIT;
        let (stdout_bytes, stdout_truncated) = out_pipe.take(drain_limit);
        let (stderr_bytes, _) = err_pipe.take(drain_limit);
        let stdout_text = String::from_utf8_lossy(&stdout_bytes).trim().to_string();
        let stderr_text = String::from_utf8_lossy(&stderr_bytes).trim().to_string();

        if !status.success() {
            let detail = if stderr_text.is_empty() {
                status.code().map_or_else(
                    || "stopped by signal".to_string(),
                    |code| format!("exit code {code}"),
                )
            } else {
                stderr_text
            };
            return Err(CmdError::failed(
                format!("{} failed: {detail}", self.program.display()),
                status.code(),
            ));
        }

        if stdout_truncated {
            return Err(CmdError::failed(
                format!(
                    "{} output exceeded the {} MiB safety limit",
                    self.program.display(),
                    MAX_STDOUT_BYTES / (1024 * 1024)
                ),
                None,
            ));
        }

        Ok(stdout_text)
    }
}

/// Client handle shared across Tauri commands.
#[derive(Clone)]
pub struct Cli {
    launcher: Arc<dyn Fn(Vec<OsString>) -> CmdResult<Launcher> + Send + Sync>,
    probe_timeout: Duration,
    read_timeout: Duration,
    network_timeout: Duration,
}

impl Cli {
    /// Locate `vago` beside `vago-ui` (or via `VAGO_CLI`) on each command so recovery works after
    /// the user restores the binary.
    pub fn beside_this_program() -> Self {
        Self {
            launcher: Arc::new(Launcher::beside_this_program),
            probe_timeout: PROBE_TIMEOUT,
            read_timeout: READ_TIMEOUT,
            network_timeout: NETWORK_TIMEOUT,
        }
    }

    #[cfg(test)]
    fn with_launcher(
        launcher: impl Fn(Vec<OsString>) -> CmdResult<Launcher> + Send + Sync + 'static,
        timeout: Duration,
    ) -> Self {
        Self {
            launcher: Arc::new(launcher),
            probe_timeout: timeout,
            read_timeout: timeout,
            network_timeout: timeout,
        }
    }

    /// Run `vago --identity` and verify that the binary identifies itself as `vago`.
    pub fn startup(&self) -> CmdResult<StartupInfo> {
        let launcher = (self.launcher)(vec![OsString::from("--identity")])?;
        let stdout = launcher.run(self.probe_timeout)?;
        let identity = parse_identity(&stdout, &launcher.program)?;
        Ok(StartupInfo {
            cli_path: launcher.program.display().to_string(),
            identity,
        })
    }

    /// Run `vago list [<harness>] [--check-updates] --json` and return the `vago.installations/1` JSON.
    pub fn list_installations(
        &self,
        harness: Option<&str>,
        check_updates: bool,
    ) -> CmdResult<Value> {
        let args = list_args(harness, check_updates)?;
        let timeout = if check_updates {
            self.network_timeout
        } else {
            self.read_timeout
        };
        let launcher = (self.launcher)(args)?;
        let stdout = launcher.run(timeout)?;
        parse_schema_json(&stdout, &launcher.program, "list", INSTALLATIONS_SCHEMA)
    }

    /// Run `vago describe --json -- <target>` and return the `vago.description/1` JSON.
    pub fn describe_installation(&self, target: &str) -> CmdResult<Value> {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return Err(CmdError::refused("Select an installation to inspect."));
        }
        let args = vec![
            OsString::from("describe"),
            OsString::from("--json"),
            OsString::from("--"),
            OsString::from(trimmed),
        ];
        let launcher = (self.launcher)(args)?;
        let stdout = launcher.run(self.read_timeout)?;
        parse_schema_json(&stdout, &launcher.program, "describe", DESCRIPTION_SCHEMA)
    }

    /// Run `vago scan --json -- <folder>` and return the `vago.scan/1` JSON.
    pub fn scan_folder(&self, folder: &str) -> CmdResult<Value> {
        let trimmed = strip_outer_quotes(folder.trim());
        if trimmed.is_empty() {
            return Err(CmdError::refused("Enter a folder path to scan."));
        }
        let args = vec![
            OsString::from("scan"),
            OsString::from("--json"),
            OsString::from("--"),
            OsString::from(trimmed),
        ];
        let launcher = (self.launcher)(args)?;
        let stdout = launcher.run(self.read_timeout)?;
        parse_schema_json(&stdout, &launcher.program, "scan", SCAN_SCHEMA)
    }
}

fn strip_outer_quotes(input: &str) -> &str {
    input
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .map(str::trim)
        .unwrap_or(input)
}

fn list_args(harness: Option<&str>, check_updates: bool) -> CmdResult<Vec<OsString>> {
    let mut args = vec![OsString::from("list")];
    if let Some(id) = harness {
        let trimmed = id.trim();
        if trimmed.is_empty() || trimmed.starts_with('-') {
            return Err(CmdError::refused(format!("invalid harness filter: {id:?}")));
        }
        args.push(OsString::from(trimmed));
    }
    if check_updates {
        args.push(OsString::from("--check-updates"));
    }
    args.push(OsString::from("--json"));
    Ok(args)
}

fn parse_identity(stdout: &str, program: &Path) -> CmdResult<CliIdentity> {
    let identity: CliIdentity = serde_json::from_str(stdout).map_err(|error| {
        CmdError::failed(
            format!(
                "{} returned an unreadable --identity payload: {error}",
                program.display()
            ),
            None,
        )
    })?;
    if identity.name != "vago" {
        return Err(CmdError::failed(
            format!(
                "{} reported name {:?}, expected \"vago\"",
                program.display(),
                identity.name
            ),
            None,
        ));
    }
    Ok(identity)
}

fn parse_schema_json(
    stdout: &str,
    program: &Path,
    command: &str,
    expected_schema: &str,
) -> CmdResult<Value> {
    let value: Value = serde_json::from_str(stdout).map_err(|error| {
        CmdError::failed(
            format!(
                "{} returned unreadable JSON for `{command}`: {error}",
                program.display()
            ),
            None,
        )
    })?;
    let actual = value.get("schema").and_then(Value::as_str);
    if actual != Some(expected_schema) {
        return Err(CmdError::failed(
            format!(
                "{} returned schema {:?} for `{command}`, expected {:?}",
                program.display(),
                actual,
                expected_schema
            ),
            None,
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    fn fake_launcher(mode: &str) -> Launcher {
        let script = match mode {
            "ok" => r#"printf '%s\n' '{"name":"vago","version":"0.1.0","target":"other"}'"#,
            "wrong_name" => {
                r#"printf '%s\n' '{"name":"mukade","version":"0.1.0","target":"other"}'"#
            }
            "list_ok" => r#"printf '%s\n' '{"schema":"vago.installations/1","installations":[]}'"#,
            "describe_ok" => {
                r#"printf '%s\n' '{"schema":"vago.description/1","installation":{},"inspection":{}}'"#
            }
            "scan_ok" => {
                r#"printf '%s\n' '{"schema":"vago.scan/1","scanned_folders":[],"found":[],"added":0}'"#
            }
            "wrong_schema" => r#"printf '%s\n' '{"schema":"vago.other/99"}'"#,
            "bad_json" => "printf 'not-json\\n'",
            "fail" => "printf 'simulated refusal\\n' >&2; exit 2",
            "hang" => "exec sleep 5",
            _ => "exit 1",
        };
        Launcher {
            program: PathBuf::from("sh"),
            args: vec![OsString::from("-c"), OsString::from(script)],
            env: Vec::new(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn run_stops_pipe_holders_after_exit_and_timeout() {
        for (exit, success) in [("exit 0", true), ("exit 7", false), ("sleep 4", false)] {
            let folder = tempfile::tempdir().unwrap();
            let marker = folder.path().join("escaped");
            let mut launcher = fake_launcher("ok");
            launcher.args = vec![
                "-c".into(),
                format!("(sleep 0.6 && touch \"$1\") & {exit}").into(),
                "sh".into(),
                marker.as_os_str().into(),
            ];
            assert_eq!(launcher.run(Duration::from_millis(300)).is_ok(), success);
            std::thread::sleep(Duration::from_millis(700));
            assert!(!marker.exists(), "descendant survived {exit}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn closing_a_successful_windows_command_ends_its_background_helper() {
        let temp = tempfile::tempdir().unwrap();
        let marker = temp.path().join("escaped");
        let script = temp.path().join("helper.cmd");
        std::fs::write(
            &script,
            "@echo started > \"%VAGO_STARTED%\"\r\n@ping -n 5 127.0.0.1 >nul\r\n@echo escaped > \"%VAGO_MARKER%\"\r\n",
        )
        .unwrap();
        let mut launcher = fake_launcher("ok");
        launcher.args = vec![
            "/d".into(),
            "/c".into(),
            r#"start "" /b cmd.exe /d /c call "%VAGO_HELPER%" & ping -n 2 127.0.0.1 >nul & echo launched"#.into(),
        ];
        launcher.env = vec![
            ("VAGO_MARKER".into(), marker.as_os_str().into()),
            ("VAGO_HELPER".into(), script.as_os_str().into()),
            (
                "VAGO_STARTED".into(),
                temp.path().join("started").into_os_string(),
            ),
        ];
        assert_eq!(launcher.run(Duration::from_secs(8)).unwrap(), "launched");
        assert!(temp.path().join("started").exists());
        std::thread::sleep(Duration::from_secs(5));
        assert!(!marker.exists());
    }

    #[cfg(windows)]
    fn fake_launcher(mode: &str) -> Launcher {
        let script = match mode {
            "ok" => r#"echo {"name":"vago","version":"0.1.0","target":"other"}"#,
            "wrong_name" => r#"echo {"name":"mukade","version":"0.1.0","target":"other"}"#,
            "list_ok" => r#"echo {"schema":"vago.installations/1","installations":[]}"#,
            "describe_ok" => {
                r#"echo {"schema":"vago.description/1","installation":{},"inspection":{}}"#
            }
            "scan_ok" => {
                r#"echo {"schema":"vago.scan/1","scanned_folders":[],"found":[],"added":0}"#
            }
            "wrong_schema" => r#"echo {"schema":"vago.other/99"}"#,
            "bad_json" => "echo not-json",
            "fail" => "echo simulated refusal 1>&2 & exit /b 2",
            "hang" => "ping -n 6 127.0.0.1 >nul",
            _ => "exit /b 1",
        };
        Launcher {
            program: PathBuf::from("cmd"),
            args: vec![OsString::from("/C"), OsString::from(script)],
            env: Vec::new(),
        }
    }

    fn fake_cli(mode: &str, timeout: Duration) -> (Cli, Arc<Mutex<Vec<Vec<OsString>>>>) {
        let mode = mode.to_string();
        let captured = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&captured);
        let cli = Cli::with_launcher(
            move |args| {
                seen.lock().unwrap().push(args);
                Ok(fake_launcher(&mode))
            },
            timeout,
        );
        (cli, captured)
    }

    #[test]
    fn missing_cli_is_refused_with_clear_recovery_message() {
        let folder = std::env::temp_dir().join(format!("vago-ui-none-{}", std::process::id()));
        let err = Launcher::resolve(
            None,
            &folder.join("vago-ui"),
            vec![OsString::from("--identity")],
        )
        .unwrap_err();
        assert_eq!(err.kind, "not_found");
        assert!(err.message.contains(executable_name()), "{}", err.message);
        assert!(err.message.contains(VARIABLE), "{}", err.message);
    }

    #[test]
    fn explicit_override_path_is_used_when_present() {
        let current = std::env::current_exe().unwrap();
        let launcher = Launcher::resolve(
            Some(current.clone()),
            Path::new("ignored"),
            vec![OsString::from("--identity")],
        )
        .unwrap();
        assert_eq!(launcher.program, current);
        assert_eq!(launcher.args, vec![OsString::from("--identity")]);
    }

    #[test]
    fn startup_parses_valid_identity_payload() {
        let (cli, seen) = fake_cli("ok", PROBE_TIMEOUT);
        let info = cli.startup().unwrap();
        assert_eq!(
            info.identity,
            CliIdentity {
                name: "vago".to_string(),
                version: "0.1.0".to_string(),
                target: "other".to_string(),
            }
        );
        assert_eq!(
            seen.lock().unwrap().as_slice(),
            &[vec![OsString::from("--identity")]]
        );
    }

    #[test]
    fn startup_rejects_wrong_name_invalid_json_failure_and_timeout() {
        let wrong = fake_cli("wrong_name", PROBE_TIMEOUT)
            .0
            .startup()
            .unwrap_err();
        assert_eq!(wrong.kind, "failed");
        assert!(
            wrong.message.contains("expected \"vago\""),
            "{}",
            wrong.message
        );

        let bad = fake_cli("bad_json", PROBE_TIMEOUT).0.startup().unwrap_err();
        assert_eq!(bad.kind, "failed");
        assert!(
            bad.message.contains("unreadable --identity"),
            "{}",
            bad.message
        );

        let fail = fake_cli("fail", PROBE_TIMEOUT).0.startup().unwrap_err();
        assert_eq!(fail.kind, "failed");
        assert_eq!(fail.exit_code, Some(2));
        assert!(
            fail.message.contains("simulated refusal"),
            "{}",
            fail.message
        );

        let slow = fake_cli("hang", Duration::from_millis(150))
            .0
            .startup()
            .unwrap_err();
        assert_eq!(slow.kind, "failed");
        assert!(slow.message.contains("did not finish"), "{}", slow.message);
    }

    #[test]
    fn finder_commands_build_expected_cli_args_strip_quotes_and_validate_schemas() {
        let (list_cli, list_seen) = fake_cli("list_ok", PROBE_TIMEOUT);
        let payload = list_cli.list_installations(Some("codex"), true).unwrap();
        assert_eq!(payload["schema"], INSTALLATIONS_SCHEMA);
        assert_eq!(
            list_seen.lock().unwrap().as_slice(),
            &[vec![
                OsString::from("list"),
                OsString::from("codex"),
                OsString::from("--check-updates"),
                OsString::from("--json"),
            ]]
        );

        let (desc_cli, desc_seen) = fake_cli("describe_ok", PROBE_TIMEOUT);
        let desc = desc_cli.describe_installation("-dash-target").unwrap();
        assert_eq!(desc["schema"], DESCRIPTION_SCHEMA);
        assert_eq!(
            desc_seen.lock().unwrap().as_slice(),
            &[vec![
                OsString::from("describe"),
                OsString::from("--json"),
                OsString::from("--"),
                OsString::from("-dash-target"),
            ]]
        );

        let (scan_cli, scan_seen) = fake_cli("scan_ok", PROBE_TIMEOUT);
        let scanned = scan_cli.scan_folder(" \"D:\\Portables\" ").unwrap();
        assert_eq!(scanned["schema"], SCAN_SCHEMA);
        assert_eq!(
            scan_seen.lock().unwrap().as_slice(),
            &[vec![
                OsString::from("scan"),
                OsString::from("--json"),
                OsString::from("--"),
                OsString::from("D:\\Portables"),
            ]]
        );
    }

    #[test]
    fn finder_commands_refuse_blank_inputs_and_wrong_schemas() {
        let (cli, _) = fake_cli("wrong_schema", PROBE_TIMEOUT);
        assert_eq!(
            cli.describe_installation("   ").unwrap_err().kind,
            "refused"
        );
        assert_eq!(cli.scan_folder("").unwrap_err().kind, "refused");
        assert_eq!(cli.scan_folder(" \"\" ").unwrap_err().kind, "refused");
        assert_eq!(
            cli.list_installations(Some("--bad"), false)
                .unwrap_err()
                .kind,
            "refused"
        );
        let mismatch = cli.list_installations(None, false).unwrap_err();
        assert_eq!(mismatch.kind, "failed");
        assert!(
            mismatch.message.contains(INSTALLATIONS_SCHEMA),
            "{}",
            mismatch.message
        );
    }
}
