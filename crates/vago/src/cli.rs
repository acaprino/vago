use crate::http;
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use vago_core::catalog;
use vago_core::finder::{
    self, FinderContext, InstallationDescription, InstallationList, ScanReport,
};
use vago_core::versions::{self, FeedKind, VERSIONS_SCHEMA, VersionsReport};

const USAGE: &str = "\
vago: find, install and keep coding-agent harnesses

Usage:
  vago list [<harness>] [--check-updates] [--json]
  vago describe <target> [--json]
  vago scan <folder>... [--json]
  vago versions <harness> [--offline] [--json]
  vago --identity
  vago --version
  vago --help
";

/// Errors produced while parsing or running a CLI command.
#[derive(Debug)]
pub(crate) enum CliError {
    MissingCommand,
    InvalidUtf8,
    UnexpectedArguments(&'static str),
    UnknownCommand(String),
    InvalidUsage(String),
    Failed(String),
    Io(io::Error),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCommand => f.write_str(USAGE.trim_end()),
            Self::InvalidUtf8 => f.write_str("command is not valid UTF-8"),
            Self::UnexpectedArguments(flag) => write!(f, "{flag} takes no arguments"),
            Self::UnknownCommand(command) => write!(f, "unknown command: {command}"),
            Self::InvalidUsage(msg) | Self::Failed(msg) => f.write_str(msg),
            Self::Io(err) => err.fmt(f),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::MissingCommand
            | Self::InvalidUtf8
            | Self::UnexpectedArguments(_)
            | Self::UnknownCommand(_)
            | Self::InvalidUsage(_)
            | Self::Failed(_) => None,
        }
    }
}

/// Run the Vago command line against `args` (excluding argv[0]), writing output to `out`.
pub(crate) fn run<W: Write>(args: &[OsString], out: &mut W) -> Result<(), CliError> {
    let Some((raw_command, rest)) = args.split_first() else {
        return Err(CliError::MissingCommand);
    };
    let Some(command) = raw_command.to_str() else {
        return Err(CliError::InvalidUtf8);
    };

    match command {
        "--identity" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--identity"));
            }
            write_stdout(out, format_args!("{}\n", vago_core::identity().to_json()))
        }
        "-V" | "--version" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--version"));
            }
            write_stdout(
                out,
                format_args!("{} {}\n", vago_core::NAME, vago_core::VERSION),
            )
        }
        "-h" | "--help" | "help" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--help"));
            }
            write_stdout(out, format_args!("{USAGE}"))
        }
        "list" => cmd_list(rest, out),
        "describe" => cmd_describe(rest, out),
        "scan" => cmd_scan(rest, out),
        "versions" => cmd_versions(rest, out),
        other => Err(CliError::UnknownCommand(other.to_owned())),
    }
}

fn cmd_list<W: Write>(args: &[OsString], out: &mut W) -> Result<(), CliError> {
    let mut harness: Option<String> = None;
    let mut json = false;
    let mut check_updates = false;

    for raw in args {
        let arg = raw.to_str().ok_or(CliError::InvalidUtf8)?;
        match arg {
            "--json" => json = true,
            "--check-updates" => check_updates = true,
            other if other.starts_with('-') => {
                return Err(CliError::InvalidUsage(format!(
                    "unknown option for list: {other}"
                )));
            }
            positional => {
                if harness.is_some() {
                    return Err(CliError::InvalidUsage(
                        "list accepts at most one harness id".to_string(),
                    ));
                }
                if catalog::entry(positional).is_none() {
                    return Err(CliError::InvalidUsage(format!(
                        "unknown harness id: {positional} (known: {})",
                        catalog::HARNESS_IDS.join(", ")
                    )));
                }
                harness = Some(positional.to_string());
            }
        }
    }

    let ctx = FinderContext::from_host();
    let mut list = finder::find_installations(&ctx, harness.as_deref());
    if check_updates {
        attach_latest_versions(&ctx.platform, &mut list);
    }

    if json {
        let serialized = list
            .to_json_pretty()
            .map_err(|err| CliError::Failed(format!("JSON serialization failed: {err}")))?;
        write_stdout(out, format_args!("{serialized}\n"))
    } else {
        write_stdout(out, format_args!("{}", format_list_text(&list)))
    }
}

fn cmd_describe<W: Write>(args: &[OsString], out: &mut W) -> Result<(), CliError> {
    let mut target: Option<String> = None;
    let mut json = false;
    let mut end_of_options = false;

    for raw in args {
        let arg = raw.to_str().ok_or(CliError::InvalidUtf8)?;
        if !end_of_options {
            match arg {
                "--" => {
                    end_of_options = true;
                    continue;
                }
                "--json" => {
                    json = true;
                    continue;
                }
                other if other.starts_with('-') => {
                    return Err(CliError::InvalidUsage(format!(
                        "unknown option for describe: {other}"
                    )));
                }
                _ => {}
            }
        }
        if target.is_some() {
            return Err(CliError::InvalidUsage(
                "describe accepts exactly one target".to_string(),
            ));
        }
        target = Some(arg.to_string());
    }

    let target = target.ok_or_else(|| {
        CliError::InvalidUsage("Usage: vago describe <target> [--json]".to_string())
    })?;

    let ctx = FinderContext::from_host();
    let description = finder::describe_target(&ctx, &target).map_err(CliError::Failed)?;

    if json {
        let serialized = description
            .to_json_pretty()
            .map_err(|err| CliError::Failed(format!("JSON serialization failed: {err}")))?;
        write_stdout(out, format_args!("{serialized}\n"))
    } else {
        write_stdout(out, format_args!("{}", format_describe_text(&description)))
    }
}

fn cmd_scan<W: Write>(args: &[OsString], out: &mut W) -> Result<(), CliError> {
    let ctx = FinderContext::for_scan();
    let home = ctx.vars.home.as_deref();
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut json = false;
    let mut end_of_options = false;

    for raw in args {
        if !end_of_options && let Some(arg) = raw.to_str() {
            if arg == "--" {
                end_of_options = true;
                continue;
            }
            if arg == "--json" {
                json = true;
                continue;
            }
            if arg.starts_with('-') {
                return Err(CliError::InvalidUsage(format!(
                    "unknown option for scan: {arg}"
                )));
            }
        }
        folders.push(expand_tilde(raw, home));
    }

    if folders.is_empty() {
        return Err(CliError::InvalidUsage(
            "Usage: vago scan <folder>... [--json]".to_string(),
        ));
    }
    for folder in &folders {
        if !folder.is_dir() {
            return Err(CliError::Failed(format!(
                "folder does not exist: {}",
                folder.display()
            )));
        }
    }

    let report = finder::scan_and_register(&ctx, &folders).map_err(CliError::Failed)?;

    if json {
        let serialized = report
            .to_json_pretty()
            .map_err(|err| CliError::Failed(format!("JSON serialization failed: {err}")))?;
        write_stdout(out, format_args!("{serialized}\n"))
    } else {
        write_stdout(out, format_args!("{}", format_scan_text(&report)))
    }
}

fn cmd_versions<W: Write>(args: &[OsString], out: &mut W) -> Result<(), CliError> {
    let mut harness: Option<String> = None;
    let mut json = false;
    let mut offline = false;

    for raw in args {
        let arg = raw.to_str().ok_or(CliError::InvalidUtf8)?;
        match arg {
            "--json" => json = true,
            "--offline" => offline = true,
            other if other.starts_with('-') => {
                return Err(CliError::InvalidUsage(format!(
                    "unknown option for versions: {other}"
                )));
            }
            positional => {
                if harness.is_some() {
                    return Err(CliError::InvalidUsage(
                        "versions accepts exactly one harness id".to_string(),
                    ));
                }
                harness = Some(positional.to_string());
            }
        }
    }

    let harness = harness.ok_or_else(|| {
        CliError::InvalidUsage("Usage: vago versions <harness> [--offline] [--json]".to_string())
    })?;
    let entry = catalog::entry(&harness).ok_or_else(|| {
        CliError::InvalidUsage(format!(
            "unknown harness id: {harness} (known: {})",
            catalog::HARNESS_IDS.join(", ")
        ))
    })?;
    let source = versions::source_for(&harness, catalog::platform())
        .ok_or_else(|| CliError::Failed(format!("no version source configured for {harness}")))?;

    let (latest, list, error) = if offline {
        (None, Vec::new(), None)
    } else {
        match http::fetch_text(&source.url, accept_header_for(source.kind))
            .and_then(|body| versions::parse_feed(source.kind, &body, 20))
        {
            Ok((latest, list)) => (latest, list, None),
            Err(err) => (None, Vec::new(), Some(err)),
        }
    };

    let fetch_error = error.clone();
    let report = VersionsReport {
        schema: VERSIONS_SCHEMA.to_string(),
        harness: entry.id.clone(),
        display: entry.display.clone(),
        source_url: source.url,
        verified_version: source.verified_version.map(str::to_owned),
        latest,
        versions: list,
        error,
    };

    if json {
        let serialized = report
            .to_json_pretty()
            .map_err(|err| CliError::Failed(format!("JSON serialization failed: {err}")))?;
        write_stdout(out, format_args!("{serialized}\n"))?;
    } else {
        write_stdout(out, format_args!("{}", format_versions_text(&report)))?;
    }

    if !offline && let Some(err) = fetch_error {
        return Err(CliError::Failed(err));
    }
    Ok(())
}

fn accept_header_for(kind: FeedKind) -> &'static str {
    match kind {
        FeedKind::NpmRegistry => "application/vnd.npm.install-v1+json, application/json",
        FeedKind::GithubTags | FeedKind::AntigravityManifest => "application/json",
    }
}

fn attach_latest_versions(platform: &str, list: &mut InstallationList) {
    let unique_harnesses: Vec<String> = list
        .installations
        .iter()
        .map(|rec| rec.harness.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let results: Vec<(String, Result<Option<String>, String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = unique_harnesses
            .iter()
            .map(|harness| {
                let harness = harness.clone();
                scope.spawn(move || {
                    let Some(source) = versions::source_for(&harness, platform) else {
                        return (harness, Ok(None));
                    };
                    let outcome = http::fetch_text(&source.url, accept_header_for(source.kind))
                        .and_then(|body| versions::parse_feed(source.kind, &body, 1))
                        .map(|(latest, _)| latest);
                    (harness, outcome)
                })
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    });

    let mut latest_by_harness: HashMap<String, Option<String>> = HashMap::new();
    for (harness, outcome) in results {
        match outcome {
            Ok(latest) => {
                latest_by_harness.insert(harness, latest);
            }
            Err(err) => {
                list.update_errors.insert(harness, err);
            }
        }
    }

    for record in &mut list.installations {
        if let Some(latest) = latest_by_harness.get(&record.harness) {
            record.latest_version = latest.clone();
        }
    }
}

fn format_list_text(list: &InstallationList) -> String {
    let mut out = String::new();
    for rec in &list.installations {
        let ver = rec.version.as_deref().unwrap_or("-");
        let update_suffix = match (&rec.version, &rec.latest_version) {
            (Some(cur), Some(lat)) if cur != lat => format!(" (latest {lat})"),
            (None, Some(lat)) => format!(" (latest {lat})"),
            _ => String::new(),
        };
        let exe = rec.executable.as_ref().map_or("-", |e| e.path.as_str());
        let active_tag = if rec.active { " [active]" } else { "" };
        let bundled_tag = if rec.bundled { " [bundled]" } else { "" };
        let moved_tag = if rec.moved { " [moved]" } else { "" };
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!(
                "{:<28} {:<10} {:<14} {:<10} {}{}{}  {}{}{}\n",
                rec.name,
                rec.kind,
                rec.method,
                rec.status,
                ver,
                update_suffix,
                active_tag,
                exe,
                bundled_tag,
                moved_tag,
            ),
        );
        if let Some(interrupted) = &rec.interrupted_operation {
            let _ = fmt::Write::write_fmt(&mut out, format_args!("  ! {interrupted}\n"));
        }
        if let Some(marker_err) = &rec.marker_error {
            let _ = fmt::Write::write_fmt(&mut out, format_args!("  ! marker: {marker_err}\n"));
        }
    }
    for warning in &list.warnings {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("Warning: {warning}\n"));
    }
    for (harness, err) in &list.update_errors {
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!("Update check failed ({harness}): {err}\n"),
        );
    }
    out
}

fn format_describe_text(desc: &InstallationDescription) -> String {
    let rec = &desc.installation;
    let insp = &desc.inspection;
    let mut out = String::new();
    let _ = fmt::Write::write_fmt(
        &mut out,
        format_args!(
            "{} ({})\n  target:   {}\n  kind:     {}{}\n  method:   {}\n  status:   {}\n  version:  {}\n  program:  {}\n",
            rec.name,
            rec.harness,
            rec.target,
            rec.kind,
            if rec.bundled {
                " (bundled, not managed)"
            } else {
                ""
            },
            rec.method,
            rec.status,
            rec.version.as_deref().unwrap_or("-"),
            rec.executable.as_ref().map_or("-", |e| e.path.as_str()),
        ),
    );
    if let Some(folder) = &rec.folder {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("  folder:   {folder}\n"));
    }
    if let Some(recovery) = &desc.moved_recovery {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("  moved:    {recovery}\n"));
    }
    if let Some(interrupted) = &rec.interrupted_operation {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("  warning:  {interrupted}\n"));
    }
    let login_note = rec
        .home
        .login_note
        .as_deref()
        .map_or_else(String::new, |n| format!(" ({n})"));
    let _ = fmt::Write::write_fmt(
        &mut out,
        format_args!(
            "\nHome:\n  path:     {}\n  source:   {}\n  size:     {}\n  login:    {}{}\n",
            rec.home.path.as_deref().unwrap_or("-"),
            rec.home.source,
            format_size(rec.home.size_bytes, rec.home.size_approximate),
            if rec.home.login_present {
                "present"
            } else {
                "not detected"
            },
            login_note,
        ),
    );
    for conflict in &rec.home.conflicts {
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!("  conflict: {} -> {}\n", conflict.source, conflict.path),
        );
    }
    for err in &rec.home.unreadable_sources {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("  unreadable: {err}\n"));
    }
    if !desc.sharing_home_with.is_empty() {
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!("  shared:   {}\n", desc.sharing_home_with.join(", ")),
        );
    }
    if !insp.credential_overrides.is_empty() {
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!(
                "\nCredential env overrides (outrank login): {}\n",
                insp.credential_overrides.join(", ")
            ),
        );
    }
    let existing_parts: Vec<_> = insp.parts.iter().filter(|p| p.exists).collect();
    if !existing_parts.is_empty() {
        out.push_str("\nHome entries present:\n");
        for part in existing_parts {
            let disp = if part.disposable && part.verified {
                " [disposable]"
            } else {
                ""
            };
            let _ = fmt::Write::write_fmt(
                &mut out,
                format_args!(
                    "  {:<12} {:>10}  {}{}\n",
                    part.kind,
                    format_size(part.size_bytes, part.size_approximate),
                    part.path,
                    disp
                ),
            );
        }
    }
    if !insp.co_tenants.is_empty() {
        out.push_str("\nCo-tenants:\n");
        for tenant in &insp.co_tenants {
            let state = if tenant.present {
                "present"
            } else {
                "not detected"
            };
            let _ = fmt::Write::write_fmt(
                &mut out,
                format_args!("  {} [{}] — {}\n", tenant.name, state, tenant.impact),
            );
        }
    }
    if !insp.services.is_empty() {
        out.push_str("\nServices:\n");
        for svc in &insp.services {
            let state = if svc.running { "running" } else { "stopped" };
            let stop = svc
                .stop_command
                .as_deref()
                .unwrap_or("no verified stop command");
            let _ = fmt::Write::write_fmt(
                &mut out,
                format_args!("  {} [{}] (stop: {})\n", svc.name, state, stop),
            );
        }
    }
    if !insp.outside_writes.is_empty() {
        out.push_str("\nStays outside home:\n");
        for item in &insp.outside_writes {
            let _ = fmt::Write::write_fmt(&mut out, format_args!("  - {item}\n"));
        }
    }
    if !desc.versions_kept.is_empty() {
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!("\nVersions kept: {}\n", desc.versions_kept.join(", ")),
        );
    }
    out
}

fn format_scan_text(report: &ScanReport) -> String {
    let mut out = String::new();
    let _ = fmt::Write::write_fmt(
        &mut out,
        format_args!(
            "Found {} portable cop{} ({} added to registry).\n",
            report.found.len(),
            if report.found.len() == 1 { "y" } else { "ies" },
            report.added
        ),
    );
    for item in &report.found {
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!(
                "  {} [{}] {} ({}) -> {}\n",
                item.name,
                item.origin,
                item.harness,
                item.version.as_deref().unwrap_or("-"),
                item.folder
            ),
        );
    }
    for warning in &report.warnings {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("Warning: {warning}\n"));
    }
    out
}

fn format_versions_text(report: &VersionsReport) -> String {
    let mut out = String::new();
    let _ = fmt::Write::write_fmt(
        &mut out,
        format_args!(
            "{} ({})\n  source:   {}\n  verified: {}\n  latest:   {}\n",
            report.display,
            report.harness,
            report.source_url,
            report.verified_version.as_deref().unwrap_or("-"),
            report.latest.as_deref().unwrap_or("-"),
        ),
    );
    if let Some(err) = &report.error {
        let _ = fmt::Write::write_fmt(&mut out, format_args!("  error:    {err}\n"));
    }
    if !report.versions.is_empty() {
        let _ = fmt::Write::write_fmt(
            &mut out,
            format_args!("  offered:  {}\n", report.versions.join(", ")),
        );
    }
    out
}

fn expand_tilde(raw: &OsStr, home: Option<&Path>) -> PathBuf {
    let (Some(home), Some(text)) = (home, raw.to_str()) else {
        return PathBuf::from(raw);
    };
    if text == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        let mut out = home.to_path_buf();
        for segment in rest.split(['/', '\\']).filter(|seg| !seg.is_empty()) {
            out.push(segment);
        }
        return out;
    }
    PathBuf::from(raw)
}

fn format_size(bytes: u64, approximate: bool) -> String {
    if approximate {
        format!(">= {}", format_bytes(bytes))
    } else {
        format_bytes(bytes)
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn write_stdout<W: Write>(out: &mut W, args: fmt::Arguments<'_>) -> Result<(), CliError> {
    let result = out.write_fmt(args).and_then(|()| out.flush());
    match result {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(CliError::Io(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailingWriter {
        write_error: Option<io::ErrorKind>,
        flush_error: Option<io::ErrorKind>,
    }

    impl Write for FailingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            match self.write_error {
                Some(kind) => Err(io::Error::new(kind, "write failed")),
                None => Ok(buf.len()),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            match self.flush_error {
                Some(kind) => Err(io::Error::new(kind, "flush failed")),
                None => Ok(()),
            }
        }
    }

    #[test]
    fn broken_pipe_is_ignored_on_write_and_flush() {
        let args = vec![OsString::from("--identity")];

        let mut on_write = FailingWriter {
            write_error: Some(io::ErrorKind::BrokenPipe),
            flush_error: None,
        };
        assert!(run(&args, &mut on_write).is_ok());

        let mut on_flush = FailingWriter {
            write_error: None,
            flush_error: Some(io::ErrorKind::BrokenPipe),
        };
        assert!(run(&args, &mut on_flush).is_ok());
    }

    #[test]
    fn non_broken_pipe_io_error_is_propagated() {
        let args = vec![OsString::from("--identity")];

        let mut on_write = FailingWriter {
            write_error: Some(io::ErrorKind::PermissionDenied),
            flush_error: None,
        };
        assert!(matches!(
            run(&args, &mut on_write),
            Err(CliError::Io(err)) if err.kind() == io::ErrorKind::PermissionDenied
        ));

        let mut on_flush = FailingWriter {
            write_error: None,
            flush_error: Some(io::ErrorKind::PermissionDenied),
        };
        assert!(matches!(
            run(&args, &mut on_flush),
            Err(CliError::Io(err)) if err.kind() == io::ErrorKind::PermissionDenied
        ));
    }

    #[test]
    fn formats_byte_sizes_cleanly() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(2 * 1024 * 1024), "2.0 MB");
        assert_eq!(format_size(1536, false), "1.5 KB");
        assert_eq!(format_size(1536, true), ">= 1.5 KB");
    }

    #[test]
    fn expand_tilde_resolves_home_prefix_without_altering_other_paths() {
        let home = Path::new("/users/alice");
        assert_eq!(expand_tilde(OsStr::new("~"), Some(home)), home);
        assert_eq!(expand_tilde(OsStr::new("~/"), Some(home)), home);
        assert_eq!(
            expand_tilde(OsStr::new("~/portables/work"), Some(home)),
            home.join("portables").join("work")
        );
        assert_eq!(
            expand_tilde(OsStr::new("~\\portables\\work"), Some(home)),
            home.join("portables").join("work")
        );
        assert_eq!(
            expand_tilde(OsStr::new("~bob/portables"), Some(home)),
            PathBuf::from("~bob/portables")
        );
        assert_eq!(
            expand_tilde(OsStr::new("~/portables"), None),
            PathBuf::from("~/portables")
        );
    }
}
