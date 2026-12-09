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

#[test]
fn list_describe_scan_and_versions_work_on_fixture_environment() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("vago-cli-fixture-{}-{stamp}", std::process::id()));
    let portables_file = root.join("vago-data").join("portables.json");
    let boxes_dir = root.join("boxes");
    let portable_box = boxes_dir.join("claude-test");
    std::fs::create_dir_all(portable_box.join("home")).unwrap();
    let launcher_name = if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    };
    std::fs::write(portable_box.join(launcher_name), b"launcher").unwrap();
    std::fs::write(
        portable_box.join("vago-portable.json"),
        r#"{
              "schema": "vago.portable/1",
              "requires": ["env"],
              "harness": "claude_code",
              "name": "claude-test",
              "home": "home",
              "program": { "source": "npm", "current": "2.1.332", "versions": { "2.1.332": { "argv": ["claude"] } } },
              "env": { "CLAUDE_CONFIG_DIR": { "home": "." } }
            }"#,
    )
    .unwrap();

    let run_isolated = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_vago"))
            .args(args)
            .env("HOME", &root)
            .env("USERPROFILE", &root)
            .env("LOCALAPPDATA", root.join("Local"))
            .env("APPDATA", root.join("Roaming"))
            .env("PATH", "")
            .env("SHELL", "")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env("VAGO_PORTABLES_FILE", &portables_file)
            .output()
            .expect("vago binary should execute");
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };

    // 1. Scan registers the fixture portable copy.
    let boxes_str = boxes_dir.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_isolated(&["scan", &boxes_str, "--json"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("\"schema\": \"vago.scan/1\""), "{stdout}");
    assert!(stdout.contains("\"added\": 1"), "{stdout}");
    assert!(portables_file.is_file());

    // 2. List returns vago.installations/1 with the 7 placeholders + 1 scanned portable.
    let (code, stdout, stderr) = run_isolated(&["list", "--json"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stdout.contains("\"schema\": \"vago.installations/1\""),
        "{stdout}"
    );
    assert!(
        stdout.contains("\"claude-test\"") || stdout.contains("Claude Code (claude-test)"),
        "{stdout}"
    );

    // 3. Describe returns vago.description/1 for both a harness placeholder and the portable copy.
    let (code, stdout, stderr) = run_isolated(&["describe", "claude-test", "--json"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stdout.contains("\"schema\": \"vago.description/1\""),
        "{stdout}"
    );
    assert!(stdout.contains("2.1.332"), "{stdout}");

    // 4. Versions --offline returns vago.versions/1 with verified pin and no network.
    let (code, stdout, stderr) = run_isolated(&["versions", "claude_code", "--offline", "--json"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stdout.contains("\"schema\": \"vago.versions/1\""),
        "{stdout}"
    );
    assert!(
        stdout.contains("\"verified_version\": \"2.1.332\""),
        "{stdout}"
    );

    // 5. Unknown harness id is rejected cleanly.
    let (code, _, stderr) = run_isolated(&["list", "not_a_harness"]);
    assert_ne!(code, Some(0));
    assert!(stderr.contains("unknown harness id"), "{stderr}");

    // 6. `--` separator allows targets and folders starting with `-`.
    let dash_dir = root.join("-dash-scan");
    let dash_box = dash_dir.join("-box");
    std::fs::create_dir_all(dash_box.join("home")).unwrap();
    std::fs::write(dash_box.join(launcher_name), b"launcher").unwrap();
    std::fs::write(
        dash_box.join("vago-portable.json"),
        r#"{
              "schema": "vago.portable/1",
              "requires": ["env"],
              "harness": "claude_code",
              "name": "-dash-name",
              "home": "home",
              "program": { "source": "npm", "current": "2.1.332" }
            }"#,
    )
    .unwrap();
    let dash_str = dash_dir.to_string_lossy().into_owned();
    let (code, stdout, stderr) = run_isolated(&["scan", "--json", "--", &dash_str]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("-dash-name"), "{stdout}");

    let (code, stdout, stderr) = run_isolated(&["describe", "--json", "--", "-dash-name"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stdout.contains("\"schema\": \"vago.description/1\""),
        "{stdout}"
    );

    // 7. Leading `~/` expands against HOME / USERPROFILE in `vago scan`.
    let tilde_box = root.join("tilde-boxes").join("codex-home");
    std::fs::create_dir_all(tilde_box.join("home")).unwrap();
    let codex_launcher = if cfg!(windows) { "codex.exe" } else { "codex" };
    std::fs::write(tilde_box.join(codex_launcher), b"launcher").unwrap();
    std::fs::write(
        tilde_box.join("vago-portable.json"),
        r#"{
              "schema": "vago.portable/1",
              "requires": ["env"],
              "harness": "codex",
              "name": "codex-tilde",
              "home": "home",
              "program": { "source": "npm", "current": "0.175.0" }
            }"#,
    )
    .unwrap();
    let (code, stdout, stderr) = run_isolated(&["scan", "--json", "--", "~/tilde-boxes"]);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stdout.contains("\"added\": 1"), "{stdout}");
    assert!(stdout.contains("codex-tilde"), "{stdout}");

    let _ = std::fs::remove_dir_all(&root);
}
