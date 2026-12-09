//! Bridge to the `vago` command line beside `vago-ui`.
//!
//! The desktop window links nothing of `vago-core` or `vago`: every read and operation goes
//! through the `vago` executable packaged beside it (or named by `VAGO_CLI` during development).

use crate::error::{CmdError, CmdResult};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Environment variable overriding the `vago` CLI path during development.
pub const VARIABLE: &str = "VAGO_CLI";

/// Maximum wait for a read-only CLI probe (`vago --identity`).
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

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

impl Launcher {
    /// Locate `vago` from `VAGO_CLI`, or beside the running `vago-ui` binary, configured for `--identity`.
    pub fn identity_beside_this_program() -> CmdResult<Self> {
        let named = std::env::var_os(VARIABLE).filter(|value| !value.is_empty());
        let exe = std::env::current_exe().map_err(|error| {
            CmdError::failed(format!("could not locate this executable: {error}"), None)
        })?;
        Self::resolve_identity(named.map(PathBuf::from), &exe)
    }

    /// Resolve `named` if given, otherwise `<exe_dir>/vago(.exe)`, refusing a missing file.
    pub fn resolve_identity(named: Option<PathBuf>, exe: &Path) -> CmdResult<Self> {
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
            args: vec![OsString::from("--identity")],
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
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = command.spawn().map_err(|error| {
            CmdError::failed(
                format!("{} did not start: {error}", self.program.display()),
                None,
            )
        })?;

        let Some(mut stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CmdError::failed("could not open CLI stdout pipe", None));
        };
        let Some(mut stderr) = child.stderr.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CmdError::failed("could not open CLI stderr pipe", None));
        };

        let out_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stdout.read_to_end(&mut buf);
            buf
        });
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf);
            buf
        });

        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = out_thread.join();
                        let _ = err_thread.join();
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
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err(CmdError::failed(
                        format!("could not wait for {}: {error}", self.program.display()),
                        None,
                    ));
                }
            }
        };

        let stdout_bytes = out_thread.join().unwrap_or_default();
        let stderr_bytes = err_thread.join().unwrap_or_default();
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

        Ok(stdout_text)
    }
}

/// Client handle shared across Tauri commands.
#[derive(Clone)]
pub struct Cli {
    launcher: Arc<dyn Fn() -> CmdResult<Launcher> + Send + Sync>,
    timeout: Duration,
}

impl Cli {
    /// Locate `vago` beside `vago-ui` (or via `VAGO_CLI`) on each check so recovery works after
    /// the user restores the binary.
    pub fn beside_this_program() -> Self {
        Self {
            launcher: Arc::new(Launcher::identity_beside_this_program),
            timeout: PROBE_TIMEOUT,
        }
    }

    #[cfg(test)]
    fn with_launcher(
        launcher: impl Fn() -> CmdResult<Launcher> + Send + Sync + 'static,
        timeout: Duration,
    ) -> Self {
        Self {
            launcher: Arc::new(launcher),
            timeout,
        }
    }

    /// Run `vago --identity` and verify that the binary identifies itself as `vago`.
    pub fn startup(&self) -> CmdResult<StartupInfo> {
        let launcher = (self.launcher)()?;
        let stdout = launcher.run(self.timeout)?;
        let identity = parse_identity(&stdout, &launcher.program)?;
        Ok(StartupInfo {
            cli_path: launcher.program.display().to_string(),
            identity,
        })
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_cli(mode: &str, timeout: Duration) -> Cli {
        let mode = mode.to_string();
        Cli::with_launcher(
            move || {
                Ok(Launcher {
                    program: std::env::current_exe().unwrap(),
                    args: [
                        "cli::tests::fake_vago_helper",
                        "--exact",
                        "--quiet",
                        "--nocapture",
                        "--test-threads=1",
                    ]
                    .map(OsString::from)
                    .to_vec(),
                    env: vec![("VAGO_FAKE_CLI".into(), mode.clone().into())],
                })
            },
            timeout,
        )
    }

    /// Stand-in helper invoked by the unit tests above via `current_exe()`.
    #[test]
    fn fake_vago_helper() {
        let Ok(mode) = std::env::var("VAGO_FAKE_CLI") else {
            return;
        };
        match mode.as_str() {
            "ok" => {
                println!(r#"{{"name":"vago","version":"0.1.0","target":"other"}}"#);
                std::process::exit(0);
            }
            "wrong_name" => {
                println!(r#"{{"name":"mukade","version":"0.1.0","target":"other"}}"#);
                std::process::exit(0);
            }
            "bad_json" => {
                println!("not-json");
                std::process::exit(0);
            }
            "fail" => {
                eprintln!("simulated refusal");
                std::process::exit(2);
            }
            "hang" => {
                std::thread::sleep(Duration::from_secs(5));
                std::process::exit(0);
            }
            _ => std::process::exit(1),
        }
    }

    #[test]
    fn missing_cli_is_refused_with_clear_recovery_message() {
        let folder = std::env::temp_dir().join(format!("vago-ui-none-{}", std::process::id()));
        let err = Launcher::resolve_identity(None, &folder.join("vago-ui")).unwrap_err();
        assert_eq!(err.kind, "not_found");
        assert!(err.message.contains(executable_name()), "{}", err.message);
        assert!(err.message.contains(VARIABLE), "{}", err.message);
    }

    #[test]
    fn explicit_override_path_is_used_when_present() {
        let current = std::env::current_exe().unwrap();
        let launcher =
            Launcher::resolve_identity(Some(current.clone()), Path::new("ignored")).unwrap();
        assert_eq!(launcher.program, current);
        assert_eq!(launcher.args, vec![OsString::from("--identity")]);
    }

    #[test]
    fn startup_parses_valid_identity_payload() {
        let info = fake_cli("ok", PROBE_TIMEOUT).startup().unwrap();
        assert_eq!(
            info.identity,
            CliIdentity {
                name: "vago".to_string(),
                version: "0.1.0".to_string(),
                target: "other".to_string(),
            }
        );
    }

    #[test]
    fn startup_rejects_wrong_name_invalid_json_failure_and_timeout() {
        let wrong = fake_cli("wrong_name", PROBE_TIMEOUT).startup().unwrap_err();
        assert_eq!(wrong.kind, "failed");
        assert!(
            wrong.message.contains("expected \"vago\""),
            "{}",
            wrong.message
        );

        let bad = fake_cli("bad_json", PROBE_TIMEOUT).startup().unwrap_err();
        assert_eq!(bad.kind, "failed");
        assert!(
            bad.message.contains("unreadable --identity"),
            "{}",
            bad.message
        );

        let fail = fake_cli("fail", PROBE_TIMEOUT).startup().unwrap_err();
        assert_eq!(fail.kind, "failed");
        assert_eq!(fail.exit_code, Some(2));
        assert!(
            fail.message.contains("simulated refusal"),
            "{}",
            fail.message
        );

        let slow = fake_cli("hang", Duration::from_millis(150))
            .startup()
            .unwrap_err();
        assert_eq!(slow.kind, "failed");
        assert!(slow.message.contains("did not finish"), "{}", slow.message);
    }
}
