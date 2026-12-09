//! Lightweight HTTPS GET helper using the system `curl` binary for on-demand version lookups
//! (`vago versions` and `vago list --check-updates`).

use std::process::{Command, Stdio};

/// Fetch `url` as UTF-8 text with a 10-second timeout.
pub(crate) fn fetch_text(url: &str) -> Result<String, String> {
    let program = if cfg!(windows) { "curl.exe" } else { "curl" };
    let user_agent = format!("vago/{}", vago_core::VERSION);
    let mut command = Command::new(program);
    command
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "10",
            "-H",
            "Accept: application/json",
            "-A",
            &user_agent,
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let output = command
        .output()
        .map_err(|err| format!("failed to run {program}: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if stderr.is_empty() {
            format!(
                "exit code {}",
                output
                    .status
                    .code()
                    .map_or_else(|| "signal".to_string(), |c| c.to_string())
            )
        } else {
            stderr
        };
        return Err(format!("request to {url} failed: {detail}"));
    }
    String::from_utf8(output.stdout).map_err(|err| format!("non-UTF-8 response from {url}: {err}"))
}
