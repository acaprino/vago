//! Full harness finder (`vago.installations/1`) and installation descriptor (`vago.description/1`).
//!
//! Discovers every copy on `PATH` (`where.exe` / `which -a` semantics), well-known catalog
//! locations, bundled copies (VS Code Claude Code extension), and registered portable copies.
//! Only verified disk signatures identify an install method; any unverified `[U]` rule (such as
//! `WinGet\Packages`, `Caskroom`, `Cellar`, or Pi's `install/managed-install.json`) yields
//! `"unknown"`.

use crate::catalog;
use crate::exe;
use crate::home::{self, EnvSnapshot, HomeInspection, ResolvedConfig, ResolvedHome};
use crate::marker::{self, PortableCopy, canonicalize_clean, normalized_key};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Schema identifier of `vago list --json`.
pub const INSTALLATIONS_SCHEMA: &str = "vago.installations/1";

/// Schema identifier of `vago describe --json`.
pub const DESCRIPTION_SCHEMA: &str = "vago.description/1";

/// Schema identifier of `vago scan --json`.
pub const SCAN_SCHEMA: &str = "vago.scan/1";

/// Explicit environment and filesystem context for deterministic discovery and testing.
#[derive(Debug, Clone)]
pub struct FinderContext {
    pub platform: String,
    pub vars: catalog::Vars,
    pub path_env: Option<OsString>,
    pub env: EnvSnapshot,
    pub portables_path: Option<PathBuf>,
    pub vago_data_dir: Option<PathBuf>,
    pub probe_versions: bool,
    pub version_timeout: Duration,
}

impl FinderContext {
    /// Capture the current host environment for discovery.
    #[must_use]
    pub fn from_host() -> Self {
        let platform = catalog::platform().to_string();
        let vars = catalog::Vars::from_env();
        let env = EnvSnapshot::from_host(&platform);
        let portables_path = marker::default_portables_path(&platform, &vars);
        let vago_data_dir = portables_path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        Self {
            platform,
            vars,
            path_env: std::env::var_os("PATH"),
            env,
            portables_path,
            vago_data_dir,
            probe_versions: true,
            version_timeout: Duration::from_secs(8),
        }
    }
}

/// Output of `vago list --json` (`vago.installations/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallationList {
    pub schema: String,
    pub installations: Vec<InstallationRecord>,
}

impl InstallationList {
    /// Serialize this installation list as pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// Executable reference inside an installation record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutableRef {
    pub path: String,
}

/// One discovered installation (system copy, bundled copy, placeholder, or portable copy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallationRecord {
    /// Stable target selector accepted by `vago describe <target>`.
    pub target: String,
    pub harness: String,
    pub display: String,
    /// `"system"` or `"portable"`.
    pub kind: String,
    /// True when shipped privately inside another application (e.g. VS Code extension).
    pub bundled: bool,
    /// Verified install method (`"native"`, `"standalone"`, `"npm"`, `"npm_local"`, `"npm_v1"`,
    /// `"bun"`, `"script"`, `"winget"`, `"apt"`, `"dnf"`, `"apk"`, `"docker"`, `"bundled"`,
    /// `"portable"`, `"mukade_sandbox"`, `"unknown"`, or `"none"` for a placeholder).
    pub method: String,
    pub name: String,
    pub folder: Option<String>,
    pub executable: Option<ExecutableRef>,
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    pub home: ResolvedHome,
    pub config: Option<ResolvedConfig>,
    pub active: bool,
    /// `"ok"`, `"shadowed"`, `"broken"`, `"running"`, `"missing"`, or `"not_found"`.
    pub status: String,
    /// `"system"`, `"vago_portable"`, or `"mukade_sandbox"`.
    pub origin: String,
    pub moved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interrupted_operation: Option<String>,
}

/// Full read-only report returned by `vago describe <target> --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallationDescription {
    pub schema: String,
    pub installation: InstallationRecord,
    pub inspection: HomeInspection,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions_kept: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_recovery: Option<String>,
    /// Other installations in the finder list whose home resolves to the same folder.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sharing_home_with: Vec<String>,
}

impl InstallationDescription {
    /// Serialize this description as pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// Result of `vago scan <folder>... --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanReport {
    pub schema: String,
    pub scanned_folders: Vec<String>,
    pub found: Vec<ScannedPortable>,
    pub added: usize,
    pub registry_path: Option<String>,
}

impl ScanReport {
    /// Serialize this scan report as pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// One portable copy or Mukade sandbox discovered by `vago scan`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedPortable {
    pub origin: String,
    pub harness: String,
    pub name: String,
    pub folder: String,
    pub home: String,
    pub version: Option<String>,
    pub moved: bool,
}

/// Discover all harness installations (or those of a single `harness_filter`) using `ctx`.
#[must_use]
pub fn find_installations(ctx: &FinderContext, harness_filter: Option<&str>) -> InstallationList {
    let mut installations = Vec::new();
    let harnesses: Vec<&catalog::Entry> = match harness_filter {
        Some(id) => catalog::entry(id).into_iter().collect(),
        None => catalog::catalog().harnesses.iter().collect(),
    };

    for entry in &harnesses {
        find_system_copies(ctx, entry, &mut installations);
    }

    find_portable_copies(ctx, harness_filter, &mut installations);

    InstallationList {
        schema: INSTALLATIONS_SCHEMA.to_string(),
        installations,
    }
}

/// Resolve `target` against discovered installations and return its full description.
pub fn describe_target(
    ctx: &FinderContext,
    target: &str,
) -> Result<InstallationDescription, String> {
    let list = find_installations(ctx, None);
    let record = match_target(&list.installations, target, &ctx.platform)
        .cloned()
        .ok_or_else(|| format!("installation not found: {target}"))?;

    let home_path = record.home.path.as_deref().map(Path::new);
    let is_default_home = record.kind == "system" && record.home.source == "default";
    let inspection = home::inspect_home(
        &record.harness,
        &ctx.platform,
        &ctx.vars,
        &ctx.env,
        home_path,
        is_default_home,
    );

    let mut versions_kept = Vec::new();
    if let Some(folder) = &record.folder
        && let Ok(copy) = marker::read_portable(Path::new(folder), &ctx.platform)
    {
        versions_kept = copy.versions_kept;
    }

    let moved_recovery = if record.moved {
        Some(format!(
            "Portable folder moved from {} to {}. Launching its native launcher will relocate internal paths automatically, or move it back to the original path.",
            record.old_location.as_deref().unwrap_or("(unknown)"),
            record.folder.as_deref().unwrap_or("(unknown)"),
        ))
    } else {
        None
    };

    let sharing_home_with = if let Some(ref my_home) = record.home.path {
        let my_key = normalized_key(Path::new(my_home), &ctx.platform);
        list.installations
            .iter()
            .filter(|other| {
                other.target != record.target
                    && other
                        .home
                        .path
                        .as_deref()
                        .is_some_and(|p| normalized_key(Path::new(p), &ctx.platform) == my_key)
            })
            .map(|other| other.name.clone())
            .collect()
    } else {
        Vec::new()
    };

    Ok(InstallationDescription {
        schema: DESCRIPTION_SCHEMA.to_string(),
        installation: record,
        inspection,
        versions_kept,
        moved_recovery,
        sharing_home_with,
    })
}

/// Scan `folders` for portable copies and Mukade sandboxes, persisting newly found entries in
/// `portables.json` when `ctx.portables_path` is available.
pub fn scan_and_register(ctx: &FinderContext, folders: &[PathBuf]) -> Result<ScanReport, String> {
    let copies = marker::scan_folders(folders, &ctx.platform);
    let mut added = 0usize;
    let registry_path = ctx
        .portables_path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());

    if let Some(reg_path) = &ctx.portables_path {
        let mut reg = marker::load_registry(reg_path)
            .map_err(|err| format!("failed to read {}: {err}", reg_path.display()))?;
        added = marker::merge_into_registry(&mut reg, &copies, &ctx.platform);
        if added > 0 {
            marker::save_registry(reg_path, &reg)
                .map_err(|err| format!("failed to write {}: {err}", reg_path.display()))?;
        }
    }

    let found = copies
        .into_iter()
        .map(|copy| ScannedPortable {
            origin: copy.origin.to_string(),
            harness: copy.harness,
            name: copy.name,
            folder: copy.folder.to_string_lossy().into_owned(),
            home: copy.home.to_string_lossy().into_owned(),
            version: copy.version,
            moved: copy.moved,
        })
        .collect();

    Ok(ScanReport {
        schema: SCAN_SCHEMA.to_string(),
        scanned_folders: folders
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
        found,
        added,
        registry_path,
    })
}

fn find_system_copies(
    ctx: &FinderContext,
    entry: &catalog::Entry,
    out: &mut Vec<InstallationRecord>,
) {
    let resolved_home = home::resolve_system_home(&entry.id, &ctx.platform, &ctx.vars, &ctx.env);
    let resolved_config =
        home::resolve_system_config(&entry.id, &ctx.platform, &ctx.vars, &ctx.env);
    let home_path = resolved_home.path.as_deref().map(Path::new);
    let interrupted = check_system_interrupted_lock(ctx, &entry.id);
    let running = is_home_running(&entry.id, &ctx.platform, &ctx.vars, &ctx.env, home_path);

    let extensions = exe::default_extensions_on(&entry.binary.name, &ctx.platform);
    let on_path = ctx
        .path_env
        .as_deref()
        .map(|path| exe::on_path_all_with_extensions(&entry.binary.name, path, extensions))
        .unwrap_or_default();

    let mut seen = HashSet::new();
    let mut system_copies: Vec<(PathBuf, bool, bool)> = Vec::new(); // (path, on_path, bundled)

    for candidate in on_path {
        let canon = canonicalize_clean(&candidate);
        let key = normalized_key(&canon, &ctx.platform);
        if seen.insert(key) {
            system_copies.push((candidate, true, false));
        }
    }

    for candidate in catalog::binary_candidates_with(&entry.id, &ctx.platform, &ctx.vars) {
        if !candidate.is_file() {
            continue;
        }
        let canon = canonicalize_clean(&candidate);
        let key = normalized_key(&canon, &ctx.platform);
        if seen.insert(key) {
            system_copies.push((candidate, false, false));
        }
    }

    // Bundled copies: VS Code Claude Code extension (Antigravity IDE's agy path is [U]).
    if entry.id == "claude_code"
        && let Some(user_home) = ctx.vars.home.as_deref()
    {
        for candidate in home::find_vscode_claude_binaries(user_home, &ctx.platform) {
            let canon = canonicalize_clean(&candidate);
            let key = normalized_key(&canon, &ctx.platform);
            if seen.insert(key) {
                system_copies.push((candidate, false, true));
            }
        }
    }

    let non_bundled_count = system_copies.iter().filter(|(_, _, b)| !*b).count();
    if non_bundled_count == 0 {
        out.push(InstallationRecord {
            target: entry.id.clone(),
            harness: entry.id.clone(),
            display: entry.display.clone(),
            kind: "system".to_string(),
            bundled: false,
            method: "none".to_string(),
            name: entry.display.clone(),
            folder: None,
            executable: None,
            version: None,
            latest_version: None,
            home: resolved_home.clone(),
            config: resolved_config.clone(),
            active: false,
            status: "not_found".to_string(),
            origin: "system".to_string(),
            moved: false,
            old_location: None,
            interrupted_operation: interrupted.clone(),
        });
    }

    let mut first_on_path_seen = false;
    let mut method_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    let mut built = Vec::with_capacity(system_copies.len());

    for (path, is_on_path, bundled) in system_copies {
        let windows_apps_claude = ctx.platform == "windows"
            && entry.id == "claude_code"
            && path_contains_segment_icase(&path, "WindowsApps");
        let method = if bundled {
            "bundled".to_string()
        } else {
            detect_method(&entry.id, &path, &ctx.platform, &ctx.vars, home_path)
        };
        *method_counts.entry(method.clone()).or_insert(0) += 1;

        let active = !bundled && !windows_apps_claude && is_on_path && !first_on_path_seen;
        if active {
            first_on_path_seen = true;
        }
        let shadowed = !bundled && (windows_apps_claude || (first_on_path_seen && !active));

        let (version, broken) = probe_copy_version(ctx, &entry.id, &path, home_path, &method);

        let status = if broken {
            "broken"
        } else if running && !bundled {
            "running"
        } else if shadowed {
            "shadowed"
        } else {
            "ok"
        };

        let display_path = canonicalize_clean(&path).to_string_lossy().into_owned();
        let name = if bundled {
            format!("{} (bundled)", entry.display)
        } else if non_bundled_count > 1 {
            format!("{} ({method})", entry.display)
        } else {
            entry.display.clone()
        };

        built.push((
            method,
            display_path,
            bundled,
            InstallationRecord {
                target: String::new(),
                harness: entry.id.clone(),
                display: entry.display.clone(),
                kind: "system".to_string(),
                bundled,
                method: String::new(),
                name,
                folder: None,
                executable: Some(ExecutableRef {
                    path: canonicalize_clean(&path).to_string_lossy().into_owned(),
                }),
                version,
                latest_version: None,
                home: resolved_home.clone(),
                config: resolved_config.clone(),
                active,
                status: status.to_string(),
                origin: "system".to_string(),
                moved: false,
                old_location: None,
                interrupted_operation: interrupted.clone(),
            },
        ));
    }

    for (method, display_path, bundled, mut record) in built {
        record.target = if !bundled && non_bundled_count == 1 {
            entry.id.clone()
        } else if !bundled && method_counts.get(&method).copied().unwrap_or(0) == 1 {
            format!("{}@{method}", entry.id)
        } else {
            display_path
        };
        record.method = method;
        out.push(record);
    }
}

fn find_portable_copies(
    ctx: &FinderContext,
    harness_filter: Option<&str>,
    out: &mut Vec<InstallationRecord>,
) {
    let Some(reg_path) = &ctx.portables_path else {
        return;
    };
    let Ok(registry) = marker::load_registry(reg_path) else {
        return;
    };
    for reg_entry in registry.portables {
        let folder = PathBuf::from(&reg_entry.folder);
        if let Some(copy) = marker::read_any_portable(&folder, &ctx.platform) {
            if harness_filter.is_some_and(|want| want != copy.harness) {
                continue;
            }
            out.push(record_from_portable(ctx, copy));
        } else {
            let harness = reg_entry.harness.unwrap_or_else(|| "unknown".to_string());
            if harness_filter.is_some_and(|want| want != harness) {
                continue;
            }
            let display =
                catalog::entry(&harness).map_or_else(|| harness.clone(), |e| e.display.clone());
            let copy_name = reg_entry.name.unwrap_or_else(|| {
                folder
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("portable")
                    .to_string()
            });
            out.push(InstallationRecord {
                target: reg_entry.folder.clone(),
                harness,
                display: display.clone(),
                kind: "portable".to_string(),
                bundled: false,
                method: reg_entry
                    .origin
                    .clone()
                    .unwrap_or_else(|| "portable".to_string()),
                name: format!("{display} ({copy_name})"),
                folder: Some(reg_entry.folder),
                executable: None,
                version: None,
                latest_version: None,
                home: ResolvedHome {
                    path: None,
                    source: "portable_marker".to_string(),
                    conflicts: Vec::new(),
                    unreadable_sources: Vec::new(),
                    exists: false,
                    size_bytes: 0,
                    login_present: false,
                    login_note: None,
                },
                config: None,
                active: false,
                status: "missing".to_string(),
                origin: reg_entry
                    .origin
                    .unwrap_or_else(|| "vago_portable".to_string()),
                moved: false,
                old_location: None,
                interrupted_operation: None,
            });
        }
    }
}

fn record_from_portable(ctx: &FinderContext, copy: PortableCopy) -> InstallationRecord {
    let display =
        catalog::entry(&copy.harness).map_or_else(|| copy.harness.clone(), |e| e.display.clone());
    let home = home::summarize_home(
        &copy.harness,
        &ctx.platform,
        Some(&copy.home),
        if copy.origin == "mukade_sandbox" {
            "mukade_sandbox".to_string()
        } else {
            "portable_marker".to_string()
        },
        Vec::new(),
        Vec::new(),
        &copy.login_paths,
    );
    let config = copy.config.as_ref().map(|path| ResolvedConfig {
        path: Some(path.to_string_lossy().into_owned()),
        source: if copy.origin == "mukade_sandbox" {
            "mukade_sandbox".to_string()
        } else {
            "portable_marker".to_string()
        },
        default: false,
    });
    let interrupted = check_lock_file(&copy.folder.join(".vago").join("lock"));
    let running = is_home_running(
        &copy.harness,
        &ctx.platform,
        &ctx.vars,
        &ctx.env,
        Some(&copy.home),
    );
    let launcher_exists = copy.launcher.is_file();
    let status = if !launcher_exists {
        "broken"
    } else if running {
        "running"
    } else {
        "ok"
    };
    let folder_str = copy.folder.to_string_lossy().into_owned();
    let method = if copy.origin == "mukade_sandbox" {
        "mukade_sandbox"
    } else {
        "portable"
    };
    InstallationRecord {
        target: folder_str.clone(),
        harness: copy.harness,
        display: display.clone(),
        kind: "portable".to_string(),
        bundled: false,
        method: method.to_string(),
        name: format!("{display} ({})", copy.name),
        folder: Some(folder_str),
        executable: launcher_exists.then(|| ExecutableRef {
            path: copy.launcher.to_string_lossy().into_owned(),
        }),
        version: copy.version,
        latest_version: None,
        home,
        config,
        active: false,
        status: status.to_string(),
        origin: copy.origin.to_string(),
        moved: copy.moved,
        old_location: copy.old_location,
        interrupted_operation: interrupted,
    }
}

/// Classify a system executable's installation method strictly from verified on-disk signatures.
///
/// Any path that would only match an unverified `[U]` rule (such as `WinGet\Packages`,
/// `Caskroom`, `Cellar`, or Pi's `install/managed-install.json`) returns `"unknown"`.
#[must_use]
pub fn detect_method(
    harness: &str,
    exe_path: &Path,
    platform: &str,
    vars: &catalog::Vars,
    home_path: Option<&Path>,
) -> String {
    let canonical = canonicalize_clean(exe_path);
    let pkg_info = exe::package_info(exe_path);

    match harness {
        "claude_code" => {
            if is_claude_native(exe_path, &canonical, platform, vars) {
                return "native".to_string();
            }
            if let Some(home) = home_path
                && path_starts_with_clean(&canonical, &home.join("local"), platform)
            {
                return "npm_local".to_string();
            }
            if pkg_info.as_ref().and_then(|p| p.name.as_deref())
                == Some("@anthropic-ai/claude-code")
            {
                return "npm".to_string();
            }
            if platform == "linux" {
                if Path::new("/etc/apt/sources.list.d/claude-code.list").is_file() {
                    return "apt".to_string();
                }
                if Path::new("/etc/yum.repos.d/claude-code.repo").is_file() {
                    return "dnf".to_string();
                }
                if Path::new("/etc/apk/keys/claude-code.rsa.pub").is_file() {
                    return "apk".to_string();
                }
            }
            "unknown".to_string()
        }
        "codex" => {
            if is_codex_standalone(&canonical) {
                return "standalone".to_string();
            }
            if pkg_info.as_ref().and_then(|p| p.name.as_deref()) == Some("@openai/codex") {
                return "npm".to_string();
            }
            if path_contains_segment_icase(&canonical, ".bun") {
                return "bun".to_string();
            }
            "unknown".to_string()
        }
        "opencode" => {
            if let Some(pkg) = pkg_info.as_ref().and_then(|p| p.name.as_deref()) {
                if pkg == "@opencode/cli" {
                    return "npm".to_string();
                }
                if pkg == "opencode-ai" {
                    return "npm_v1".to_string();
                }
            }
            if let Some(user_home) = vars.home.as_deref() {
                let script_dir = canonicalize_clean(&user_home.join(".opencode").join("bin"));
                if path_starts_with_clean(&canonical, &script_dir, platform) {
                    return "script".to_string();
                }
            }
            "unknown".to_string()
        }
        "pi" => {
            // Pi's managed install signature (`install/managed-install.json`) is marked [U] in the
            // facts reference, so only verified npm global copies are classified here.
            if pkg_info.as_ref().and_then(|p| p.name.as_deref())
                == Some("@earendil-works/pi-coding-agent")
            {
                return "npm".to_string();
            }
            "unknown".to_string()
        }
        "hermes" => {
            if platform == "linux" && Path::new("/etc/hermes/image-provenance.json").is_file() {
                return "docker".to_string();
            }
            if let Some(home) = home_path
                && home.join("hermes-agent").join(".git").exists()
            {
                let in_home = path_starts_with_clean(&canonical, home, platform);
                let in_local_bin = vars.home.as_deref().is_some_and(|h| {
                    path_starts_with_clean(&canonical, &h.join(".local").join("bin"), platform)
                });
                if in_home || in_local_bin {
                    return "script".to_string();
                }
            }
            "unknown".to_string()
        }
        "deepseek_harness" => {
            if pkg_info.as_ref().and_then(|p| p.name.as_deref()) == Some("@deepseek-ai/dsh") {
                return "npm".to_string();
            }
            "unknown".to_string()
        }
        "antigravity" => {
            // WinGet\Links is verified on Windows for agy; WinGet\Packages and Chocolatey are [U].
            if platform == "windows" && is_winget_link(exe_path) {
                return "winget".to_string();
            }
            if platform == "windows"
                && let Some(local) = vars.local_app_data.as_deref()
            {
                let script_bin = canonicalize_clean(&local.join("agy").join("bin"));
                if path_starts_with_clean(&canonical, &script_bin, platform) {
                    return "script".to_string();
                }
            }
            if platform != "windows"
                && let Some(user_home) = vars.home.as_deref()
            {
                let expected =
                    canonicalize_clean(&user_home.join(".local").join("bin").join("agy"));
                if marker::paths_equal_for_platform(&canonical, &expected, platform) {
                    return "script".to_string();
                }
            }
            "unknown".to_string()
        }
        _ => "unknown".to_string(),
    }
}

fn is_claude_native(
    exe_path: &Path,
    canonical: &Path,
    platform: &str,
    vars: &catalog::Vars,
) -> bool {
    let norm = canonical.to_string_lossy().replace('\\', "/");
    if norm.contains("/claude/versions/") {
        return true;
    }
    if platform == "windows"
        && let Some(user_home) = vars.home.as_deref()
    {
        let expected_bin =
            canonicalize_clean(&user_home.join(".local").join("bin").join("claude.exe"));
        if marker::paths_equal_for_platform(canonical, &expected_bin, platform) {
            let versions_dir = user_home
                .join(".local")
                .join("share")
                .join("claude")
                .join("versions");
            if let Ok(entries) = std::fs::read_dir(&versions_dir) {
                for entry in entries.filter_map(Result::ok) {
                    let candidate = entry.path();
                    if candidate.is_file() && files_byte_equal(exe_path, &candidate) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn files_byte_equal(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else {
        return false;
    };
    if !ma.is_file() || !mb.is_file() || ma.len() != mb.len() {
        return false;
    }
    let (Ok(mut fa), Ok(mut fb)) = (std::fs::File::open(a), std::fs::File::open(b)) else {
        return false;
    };
    use std::io::Read as _;
    let mut buf_a = [0u8; 8192];
    let mut buf_b = [0u8; 8192];
    loop {
        let Ok(na) = fa.read(&mut buf_a) else {
            return false;
        };
        if na == 0 {
            return true;
        }
        if fb.read_exact(&mut buf_b[..na]).is_err() || buf_a[..na] != buf_b[..na] {
            return false;
        }
    }
}

fn is_codex_standalone(canonical: &Path) -> bool {
    let norm = canonical.to_string_lossy().replace('\\', "/");
    if !norm.contains("packages/standalone/") {
        return false;
    }
    canonical
        .ancestors()
        .take(4)
        .any(|dir| dir.join("codex-package.json").is_file())
}

fn is_winget_link(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    norm.contains("/microsoft/winget/links/")
}

fn path_starts_with_clean(path: &Path, prefix: &Path, platform: &str) -> bool {
    let p_key = normalized_key(path, platform);
    let pref_key = normalized_key(&canonicalize_clean(prefix), platform);
    if p_key == pref_key {
        return true;
    }
    let sep = if platform == "windows" { '\\' } else { '/' };
    p_key.starts_with(&format!("{pref_key}{sep}"))
}

fn path_contains_segment_icase(path: &Path, segment: &str) -> bool {
    path.components().any(|comp| {
        comp.as_os_str()
            .to_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(segment))
    })
}

fn probe_copy_version(
    ctx: &FinderContext,
    harness: &str,
    exe_path: &Path,
    home_path: Option<&Path>,
    method: &str,
) -> (Option<String>, bool) {
    // npm copies: read version from package.json without spawning any process.
    if matches!(method, "npm" | "npm_local" | "npm_v1")
        && let Some(info) = exe::package_info(exe_path)
    {
        return (Some(info.version), false);
    }
    if !ctx.probe_versions {
        return (None, false);
    }
    let env = home::probe_env_for_home(harness, home_path);
    let probe = exe::probe_version_with_env(exe_path, &env, ctx.version_timeout);
    (probe.version, probe.placeholder || !probe.succeeded)
}

fn is_home_running(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
    home_path: Option<&Path>,
) -> bool {
    let inspection = home::inspect_home(harness, platform, vars, env, home_path, false);
    inspection.services.iter().any(|svc| svc.running)
}

fn check_system_interrupted_lock(ctx: &FinderContext, harness: &str) -> Option<String> {
    let data_dir = ctx.vago_data_dir.as_deref()?;
    check_lock_file(&data_dir.join("locks").join(format!("{harness}.lock")))
}

fn check_lock_file(lock_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(lock_path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let pid = val.get("pid").and_then(serde_json::Value::as_u64)?;
    let pid = u32::try_from(pid).ok()?;
    if home::is_pid_alive(pid) {
        return None;
    }
    let op = val
        .get("operation")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("operation");
    Some(format!("interrupted {op} (stale lock from dead pid {pid})"))
}

fn match_target<'a>(
    installations: &'a [InstallationRecord],
    target: &str,
    platform: &str,
) -> Option<&'a InstallationRecord> {
    // 1. Exact target id match.
    if let Some(found) = installations.iter().find(|r| r.target == target) {
        return Some(found);
    }
    // 2. Bare harness id: prefer active non-bundled system, else first non-bundled system, else placeholder.
    if catalog::entry(target).is_some() {
        let system_matches: Vec<&InstallationRecord> = installations
            .iter()
            .filter(|r| r.harness == target && r.kind == "system" && !r.bundled)
            .collect();
        if let Some(active) = system_matches.iter().find(|r| r.active) {
            return Some(active);
        }
        if let Some(first) = system_matches.first() {
            return Some(first);
        }
    }
    // 3. `<harness>@<method>` selector.
    if let Some((harness, method)) = target.split_once('@')
        && let Some(found) = installations
            .iter()
            .find(|r| r.harness == harness && r.method == method && !r.bundled)
    {
        return Some(found);
    }
    // 4. Canonical executable path or portable folder path match.
    let needle_key = normalized_key(&canonicalize_clean(Path::new(target)), platform);
    if let Some(found) = installations.iter().find(|r| {
        r.executable.as_ref().is_some_and(|e| {
            normalized_key(&canonicalize_clean(Path::new(&e.path)), platform) == needle_key
        }) || r.folder.as_deref().is_some_and(|f| {
            normalized_key(&canonicalize_clean(Path::new(f)), platform) == needle_key
        })
    }) {
        return Some(found);
    }
    // 5. Portable copy name (exact match inside `"Display (name)"`).
    let suffix = format!("({target})");
    installations
        .iter()
        .find(|r| r.kind == "portable" && r.name.ends_with(&suffix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("vago-core-finder-{tag}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn empty_ctx(root: &Path, platform: &str) -> FinderContext {
        FinderContext {
            platform: platform.to_string(),
            vars: catalog::Vars {
                home: Some(root.to_path_buf()),
                app_data: Some(root.join("AppData").join("Roaming")),
                local_app_data: Some(root.join("AppData").join("Local")),
                xdg_data_home: None,
                xdg_config_home: None,
            },
            path_env: Some(OsString::new()),
            env: EnvSnapshot::default(),
            portables_path: Some(root.join("vago-data").join("portables.json")),
            vago_data_dir: Some(root.join("vago-data")),
            probe_versions: false,
            version_timeout: Duration::from_secs(2),
        }
    }

    #[test]
    fn emits_seven_not_found_placeholders_when_nothing_is_installed() {
        let dir = TempDir::new("empty");
        let ctx = empty_ctx(&dir.0, "linux");
        let list = find_installations(&ctx, None);
        assert_eq!(list.schema, INSTALLATIONS_SCHEMA);
        assert_eq!(list.installations.len(), 7);
        for rec in &list.installations {
            assert_eq!(rec.kind, "system");
            assert_eq!(rec.status, "not_found");
            assert!(rec.executable.is_none());
            assert!(rec.version.is_none());
            assert!(!rec.active);
        }
    }

    #[test]
    fn verified_method_signatures_and_unverified_rules_stay_unknown() {
        let dir = TempDir::new("methods");
        let vars = catalog::Vars {
            home: Some(dir.0.clone()),
            app_data: Some(dir.0.join("Roaming")),
            local_app_data: Some(dir.0.join("Local")),
            xdg_data_home: None,
            xdg_config_home: None,
        };

        // 1. Claude Code Windows native byte-equal copy.
        let claude_bin = dir.0.join(".local").join("bin").join("claude.exe");
        let claude_ver = dir
            .0
            .join(".local")
            .join("share")
            .join("claude")
            .join("versions")
            .join("2.1.332");
        std::fs::create_dir_all(claude_bin.parent().unwrap()).unwrap();
        std::fs::create_dir_all(claude_ver.parent().unwrap()).unwrap();
        std::fs::write(&claude_bin, b"native-claude-binary-bytes").unwrap();
        std::fs::write(&claude_ver, b"native-claude-binary-bytes").unwrap();
        assert_eq!(
            detect_method(
                "claude_code",
                &claude_bin,
                "windows",
                &vars,
                Some(&dir.0.join(".claude"))
            ),
            "native"
        );

        // 2. Codex standalone release with codex-package.json.
        let codex_rel = dir
            .0
            .join(".codex")
            .join("packages")
            .join("standalone")
            .join("releases")
            .join("0.172.0-x86_64");
        std::fs::create_dir_all(codex_rel.join("bin")).unwrap();
        std::fs::write(codex_rel.join("codex-package.json"), "{}").unwrap();
        let codex_exe = codex_rel.join("bin").join("codex");
        std::fs::write(&codex_exe, b"codex").unwrap();
        assert_eq!(
            detect_method(
                "codex",
                &codex_exe,
                "linux",
                &vars,
                Some(&dir.0.join(".codex"))
            ),
            "standalone"
        );

        // 3. Antigravity WinGet\Links (verified) vs WinGet\Packages ([U] -> unknown).
        let agy_link = dir
            .0
            .join("Local")
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join("agy.exe");
        std::fs::create_dir_all(agy_link.parent().unwrap()).unwrap();
        std::fs::write(&agy_link, b"agy").unwrap();
        assert_eq!(
            detect_method("antigravity", &agy_link, "windows", &vars, None),
            "winget"
        );

        let agy_pkg = dir
            .0
            .join("Local")
            .join("Microsoft")
            .join("WinGet")
            .join("Packages")
            .join("agy.exe");
        std::fs::create_dir_all(agy_pkg.parent().unwrap()).unwrap();
        std::fs::write(&agy_pkg, b"agy").unwrap();
        assert_eq!(
            detect_method("antigravity", &agy_pkg, "windows", &vars, None),
            "unknown"
        );

        // 4. Pi managed-install.json is [U] -> MUST stay unknown until verified.
        let pi_home = dir.0.join(".pi").join("agent");
        std::fs::create_dir_all(pi_home.join("install")).unwrap();
        std::fs::create_dir_all(pi_home.join("bin")).unwrap();
        std::fs::write(
            pi_home.join("install").join("managed-install.json"),
            r#"{"kind":"pi-managed-install","schemaVersion":1}"#,
        )
        .unwrap();
        let pi_bin = pi_home.join("bin").join("pi");
        std::fs::write(&pi_bin, "#!/bin/sh\n").unwrap();
        assert_eq!(
            detect_method("pi", &pi_bin, "linux", &vars, Some(&pi_home)),
            "unknown"
        );

        // 5. Hermes script install (git checkout in home).
        let hermes_home = dir.0.join(".hermes");
        std::fs::create_dir_all(hermes_home.join("hermes-agent").join(".git")).unwrap();
        std::fs::create_dir_all(hermes_home.join("bin")).unwrap();
        let hermes_bin = hermes_home.join("bin").join("hermes");
        std::fs::write(&hermes_bin, "#!/bin/sh\n").unwrap();
        assert_eq!(
            detect_method("hermes", &hermes_bin, "linux", &vars, Some(&hermes_home)),
            "script"
        );

        // 6. Caskroom / Cellar ([U]) -> MUST stay unknown.
        let brew_claude = dir
            .0
            .join("opt")
            .join("homebrew")
            .join("Caskroom")
            .join("claude-code")
            .join("claude");
        std::fs::create_dir_all(brew_claude.parent().unwrap()).unwrap();
        std::fs::write(&brew_claude, b"claude").unwrap();
        assert_eq!(
            detect_method("claude_code", &brew_claude, "macos", &vars, None),
            "unknown"
        );
    }

    #[test]
    fn finds_multiple_path_copies_shadowing_bundled_and_portables() {
        let dir = TempDir::new("multi");
        let bin1 = dir.0.join("bin1");
        let bin2 = dir.0.join("bin2");
        let npm_pkg = bin2
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code");
        std::fs::create_dir_all(&bin1).unwrap();
        std::fs::create_dir_all(npm_pkg.join("bin")).unwrap();

        // Copy 1 on PATH (active).
        let first_exe = bin1.join("claude");
        std::fs::write(&first_exe, b"first").unwrap();
        // Copy 2 on PATH (npm package, shadowed by Copy 1).
        std::fs::write(
            npm_pkg.join("package.json"),
            r#"{"name":"@anthropic-ai/claude-code","version":"2.1.332","bin":{"claude":"bin/claude"}}"#,
        )
        .unwrap();
        let second_exe = npm_pkg.join("bin").join("claude");
        std::fs::write(&second_exe, b"second").unwrap();

        // Bundled VS Code extension copy.
        let vscode_bin = dir
            .0
            .join(".vscode")
            .join("extensions")
            .join("anthropic.claude-code-2.1.332")
            .join("resources")
            .join("native-binary")
            .join("claude");
        std::fs::create_dir_all(vscode_bin.parent().unwrap()).unwrap();
        std::fs::write(&vscode_bin, b"bundled").unwrap();

        // Registered portable copy.
        let portable_dir = dir.0.join("boxes").join("work-claude");
        std::fs::create_dir_all(portable_dir.join("home")).unwrap();
        std::fs::write(portable_dir.join("claude"), b"launcher").unwrap();
        std::fs::write(
            portable_dir.join(marker::MARKER_FILE),
            serde_json::json!({
                "schema": "vago.portable/1",
                "requires": ["env"],
                "harness": "claude_code",
                "name": "work-claude",
                "last_location": canonicalize_clean(&portable_dir).to_string_lossy(),
                "home": "home",
                "program": { "source": "npm", "current": "2.1.340", "versions": { "2.1.340": { "argv": ["claude"] } } },
                "env": { "CLAUDE_CONFIG_DIR": { "home": "." } }
            })
            .to_string(),
        )
        .unwrap();

        let mut ctx = empty_ctx(&dir.0, "linux");
        ctx.path_env =
            Some(std::env::join_paths([bin1.as_path(), npm_pkg.join("bin").as_path()]).unwrap());
        let scan = scan_and_register(&ctx, &[dir.0.join("boxes")]).unwrap();
        assert_eq!(scan.added, 1);

        let list = find_installations(&ctx, Some("claude_code"));
        assert_eq!(list.installations.len(), 4);
        assert!(list.installations[0].active);
        assert_eq!(list.installations[0].status, "ok");

        assert!(!list.installations[1].active);
        assert_eq!(list.installations[1].method, "npm");
        assert_eq!(list.installations[1].version.as_deref(), Some("2.1.332"));
        assert_eq!(list.installations[1].status, "shadowed");

        assert!(list.installations[2].bundled);
        assert_eq!(list.installations[2].method, "bundled");

        assert_eq!(list.installations[3].kind, "portable");
        assert_eq!(list.installations[3].version.as_deref(), Some("2.1.340"));
        assert_eq!(list.installations[3].status, "ok");

        // Describe by harness@method and by portable name.
        let desc_npm = describe_target(&ctx, "claude_code@npm").unwrap();
        assert_eq!(desc_npm.installation.method, "npm");
        assert!(!desc_npm.sharing_home_with.is_empty());

        let desc_portable = describe_target(&ctx, "work-claude").unwrap();
        assert_eq!(desc_portable.installation.kind, "portable");
        assert_eq!(desc_portable.versions_kept, vec!["2.1.340"]);
    }

    #[test]
    fn reports_stale_lock_as_interrupted_without_deleting_it() {
        let dir = TempDir::new("lock");
        let lock_file = dir.0.join("vago-data").join("locks").join("codex.lock");
        std::fs::create_dir_all(lock_file.parent().unwrap()).unwrap();
        std::fs::write(&lock_file, r#"{"pid": 99999999, "operation": "reset"}"#).unwrap();

        let ctx = empty_ctx(&dir.0, "linux");
        let list = find_installations(&ctx, Some("codex"));
        assert_eq!(list.installations.len(), 1);
        assert!(
            list.installations[0]
                .interrupted_operation
                .as_deref()
                .is_some_and(|msg| msg.contains("interrupted reset"))
        );
        assert!(
            lock_file.is_file(),
            "read-only list must never remove locks"
        );
    }
}
