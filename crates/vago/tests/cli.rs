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
fn version_and_help_succeed() {
    let (code, stdout, stderr) = run_vago(&["--version"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(
        stdout.trim_end(),
        format!("vago {}", env!("CARGO_PKG_VERSION"))
    );

    let (code, _, stderr) = run_vago(&["--version", "extra"]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("takes no arguments"), "{stderr}");

    let (code, stdout, stderr) = run_vago(&["--help"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("vago --identity"), "{stdout}");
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
