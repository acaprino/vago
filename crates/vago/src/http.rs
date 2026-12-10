//! Lightweight HTTPS GET helper using the system `curl` binary for on-demand version lookups
//! (`vago versions` and `vago list --check-updates`).

use std::io::Read;
use std::process::{Command, Stdio};

/// Maximum HTTP response size accepted from upstream version feeds (32 MiB). npm's abbreviated document of
/// `@openai/codex` was 6.5 MB on 2026-12-10 and grows with each release.
const MAX_HTTP_BYTES: usize = 32 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;

/// Fetch `url` (HTTPS only) as UTF-8 text with a 10-second timeout and 32 MiB response cap.
pub(crate) fn fetch_text(url: &str, accept: &str) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err(format!("refusing non-HTTPS URL: {url}"));
    }
    let program = if cfg!(windows) { "curl.exe" } else { "curl" };
    let user_agent = format!("vago/{}", vago_core::VERSION);
    let accept_header = format!("Accept: {accept}");
    let max_size_str = MAX_HTTP_BYTES.to_string();
    let mut command = Command::new(program);
    command
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "10",
            "--max-filesize",
            &max_size_str,
            "-H",
            &accept_header,
            "-A",
            &user_agent,
            "--",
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

    let mut child = command
        .spawn()
        .map_err(|err| format!("failed to run {program}: {err}"))?;
    let Some(stdout_pipe) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("could not open stdout pipe for {program}"));
    };
    let Some(stderr_pipe) = child.stderr.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("could not open stderr pipe for {program}"));
    };

    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe
            .take(MAX_STDERR_BYTES as u64)
            .read_to_end(&mut buf);
        buf
    });

    let mut body = Vec::new();
    let read_res = stdout_pipe
        .take((MAX_HTTP_BYTES + 1) as u64)
        .read_to_end(&mut body);
    if body.len() > MAX_HTTP_BYTES {
        let _ = child.kill();
        let _ = child.wait();
        let _ = err_thread.join();
        return Err(format!(
            "response from {url} exceeded {} bytes limit",
            MAX_HTTP_BYTES
        ));
    }

    let status = child
        .wait()
        .map_err(|err| format!("failed waiting for {program}: {err}"))?;
    let err_bytes = err_thread.join().unwrap_or_default();
    if let Err(err) = read_res {
        return Err(format!("failed reading response from {url}: {err}"));
    }

    if !status.success() {
        let stderr = String::from_utf8_lossy(&err_bytes).trim().to_string();
        let detail = if stderr.is_empty() {
            status.code().map_or_else(
                || "stopped by signal".to_string(),
                |code| format!("exit code {code}"),
            )
        } else {
            stderr
        };
        return Err(format!("request to {url} failed: {detail}"));
    }
    String::from_utf8(body).map_err(|err| format!("non-UTF-8 response from {url}: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_https_urls_without_spawning_curl() {
        let err = fetch_text("http://example.invalid/feed.json", "application/json").unwrap_err();
        assert!(err.contains("non-HTTPS"), "{err}");
        let flag_err = fetch_text("--version", "application/json").unwrap_err();
        assert!(flag_err.contains("non-HTTPS"), "{flag_err}");
    }
}
