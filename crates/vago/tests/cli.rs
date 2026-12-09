use std::process::Command;

fn run_vago(args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_vago"))
        .args(args)
        .output()
        .expect("vago binary should execute");
    (
        output.status.code(),
        String::from_utf8(output.stdout).expect("stdout must be UTF-8"),
        String::from_utf8(output.stderr).expect("stderr must be UTF-8"),
    )
}

#[test]
fn identity_prints_name_version_and_target() {
    let (code, stdout, stderr) = run_vago(&["--identity"]);
    assert_eq!(code, Some(0), "{stderr}");
    let expected_target = if cfg!(all(windows, target_arch = "x86_64", target_env = "msvc")) {
        "x86_64-pc-windows-msvc"
    } else {
        "other"
    };
    let expected = format!(
        "{{\"name\":\"vago\",\"version\":\"{}\",\"target\":\"{}\"}}",
        env!("CARGO_PKG_VERSION"),
        expected_target
    );
    assert_eq!(stdout.trim_end(), expected);
}

#[test]
fn identity_rejects_extra_arguments() {
    let (code, stdout, stderr) = run_vago(&["--identity", "extra"]);
    assert_ne!(code, Some(0));
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.contains("takes no arguments"), "{stderr}");
}

#[test]
fn version_and_help_succeed_and_reject_extra_arguments() {
    let expected_version = format!("vago {}", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V"] {
        let (code, stdout, stderr) = run_vago(&[flag]);
        assert_eq!(code, Some(0), "{stderr}");
        assert_eq!(stdout.trim_end(), expected_version);

        let (code, _, stderr) = run_vago(&[flag, "extra"]);
        assert_ne!(code, Some(0));
        assert!(stderr.contains("takes no arguments"), "{stderr}");
    }

    for flag in ["--help", "-h", "help"] {
        let (code, stdout, stderr) = run_vago(&[flag]);
        assert_eq!(code, Some(0), "{stderr}");
        assert!(stdout.contains("vago --identity"), "{stdout}");

        let (code, _, stderr) = run_vago(&[flag, "extra"]);
        assert_ne!(code, Some(0));
        assert!(stderr.contains("takes no arguments"), "{stderr}");
    }
}

#[test]
fn missing_and_unknown_commands_fail() {
    let (code, _, stderr) = run_vago(&[]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("Usage:"), "{stderr}");

    let (code, _, stderr) = run_vago(&["nope"]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("unknown command: nope"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_fails_without_panicking() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let output = Command::new(env!("CARGO_BIN_EXE_vago"))
        .arg(OsStr::from_bytes(b"\xff"))
        .output()
        .expect("vago binary should execute");
    assert_ne!(output.status.code(), Some(0));
    let stderr = String::from_utf8(output.stderr).expect("stderr must be UTF-8");
    assert!(stderr.contains("valid UTF-8"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}
