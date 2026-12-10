//! Full harness finder (`vago.installations/1`) and installation descriptor (`vago.description/1`).
//!
//! Discovers every copy on `PATH` (`where.exe` / `which -a` semantics), well-known catalog
//! locations, bundled copies (VS Code Claude Code extension), and registered portable copies.
//! Only verified disk signatures identify an install method; any unverified `[U]` rule (such as
//! `WinGet\Packages`, `Caskroom`, `Cellar`, or Pi's `install/managed-install.json`) yields
//! `"unknown"`.

use crate::catalog;
use crate::exe;
use crate::home::{self, EnvSnapshot, HomeInspection, PidTable, ResolvedConfig, ResolvedHome};
use crate::marker::{self, PortableCopy, canonicalize_clean, normalized_key};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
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
    pub pids: PidTable,
    pub portables_path: Option<PathBuf>,
    pub vago_data_dir: Option<PathBuf>,
    pub probe_versions: bool,
    pub version_timeout: Duration,
    /// Optional per-directory time budget for recursive size walks (`None` = unbounded).
    pub size_budget: Option<Duration>,
}

impl FinderContext {
    /// Capture the current host environment for discovery.
    #[must_use]
    pub fn from_host() -> Self {
        let platform = catalog::platform().to_string();
        let vars = catalog::Vars::from_env();
        let env = EnvSnapshot::from_host(&platform);
        let pids = PidTable::capture(&platform);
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
            pids,
            portables_path,
            vago_data_dir,
            probe_versions: true,
            version_timeout: Duration::from_secs(15),
            size_budget: Some(Duration::from_millis(1500)),
        }
    }

    /// Lightweight host context for `vago scan`, skipping `reg.exe` / login-shell and process-list
    /// captures that folder scanning does not read.
    #[must_use]
    pub fn for_scan() -> Self {
        let platform = catalog::platform().to_string();
        let vars = catalog::Vars::from_env();
        let portables_path = marker::default_portables_path(&platform, &vars);
        let vago_data_dir = portables_path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        Self {
            platform,
            vars,
            path_env: None,
            env: EnvSnapshot::default(),
            pids: PidTable::from_pids([]),
            portables_path,
            vago_data_dir,
            probe_versions: false,
            version_timeout: Duration::from_secs(15),
            size_budget: Some(Duration::from_millis(1500)),
        }
    }
}

/// Output of `vago list --json` (`vago.installations/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallationList {
    pub schema: String,
    pub installations: Vec<InstallationRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub update_errors: BTreeMap<String, String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker_error: Option<String>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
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

#[derive(Clone, Copy)]
struct DiscoveryOptions {
    probe_versions: bool,
    size_budget: Option<Option<Duration>>,
    check_running: bool,
}

/// Discover all harness installations (or those of a single `harness_filter`) using `ctx`.
#[must_use]
pub fn find_installations(ctx: &FinderContext, harness_filter: Option<&str>) -> InstallationList {
    find_installations_with(
        ctx,
        harness_filter,
        DiscoveryOptions {
            probe_versions: ctx.probe_versions,
            size_budget: Some(ctx.size_budget),
            check_running: true,
        },
    )
}

fn find_installations_with(
    ctx: &FinderContext,
    harness_filter: Option<&str>,
    opts: DiscoveryOptions,
) -> InstallationList {
    let harnesses: Vec<&catalog::Entry> = match harness_filter {
        Some(id) => catalog::entry(id).into_iter().collect(),
        None => catalog::catalog().harnesses.iter().collect(),
    };

    let (installations, warnings) = if harnesses.len() > 1 {
        std::thread::scope(|scope| {
            let system_handles: Vec<_> = harnesses
                .iter()
                .copied()
                .map(|entry| {
                    scope.spawn(move || {
                        let mut recs = Vec::new();
                        find_system_copies(ctx, entry, opts, &mut recs);
                        recs
                    })
                })
                .collect();
            let portable_handle = scope.spawn(|| {
                let mut recs = Vec::new();
                let mut warns = Vec::new();
                find_portable_copies(ctx, harness_filter, opts, &mut recs, &mut warns);
                (recs, warns)
            });

            let mut all = Vec::new();
            for handle in system_handles {
                if let Ok(recs) = handle.join() {
                    all.extend(recs);
                }
            }
            let mut all_warnings = Vec::new();
            if let Ok((portable_recs, portable_warns)) = portable_handle.join() {
                all.extend(portable_recs);
                all_warnings.extend(portable_warns);
            }
            (all, all_warnings)
        })
    } else {
        let mut all = Vec::new();
        let mut all_warnings = Vec::new();
        for entry in &harnesses {
            find_system_copies(ctx, entry, opts, &mut all);
        }
        find_portable_copies(ctx, harness_filter, opts, &mut all, &mut all_warnings);
        (all, all_warnings)
    };

    InstallationList {
        schema: INSTALLATIONS_SCHEMA.to_string(),
        installations,
        warnings,
        update_errors: BTreeMap::new(),
    }
}

/// Resolve `target` against discovered installations and return its full description.
pub fn describe_target(
    ctx: &FinderContext,
    target: &str,
) -> Result<InstallationDescription, String> {
    // Lightweight pass across all harnesses for target matching & sharing_home_with without
    // spawning `--version` or walking disk sizes on unrelated harnesses.
    let list = find_installations_with(
        ctx,
        None,
        DiscoveryOptions {
            probe_versions: false,
            size_budget: None,
            check_running: false,
        },
    );
    let mut record = match_target(&list.installations, target, &ctx.platform)?.clone();

    let mut versions_kept = Vec::new();
    if record.kind == "system" {
        record.home = home::resolve_system_home_with_budget(
            &record.harness,
            &ctx.platform,
            &ctx.vars,
            &ctx.env,
            Some(ctx.size_budget),
        );
        let home_path = record.home.path.as_deref().map(Path::new);
        let running = home::has_running_service(&record.harness, &ctx.vars, home_path, &ctx.pids);
        if let Some(exe_ref) = &record.executable {
            let (version, broken) = probe_copy_version(
                ctx,
                &record.harness,
                Path::new(&exe_ref.path),
                home_path,
                &record.method,
            );
            record.version = version;
            let was_shadowed = record.status == "shadowed";
            record.status = if broken {
                "broken".to_string()
            } else if running && !record.bundled {
                "running".to_string()
            } else if was_shadowed {
                "shadowed".to_string()
            } else {
                "ok".to_string()
            };
        }
    } else if let Some(folder) = &record.folder
        && let Some(Ok(copy)) = marker::inspect_any_portable(Path::new(folder), &ctx.platform)
    {
        versions_kept = copy.versions_kept.clone();
        record = record_from_portable(
            ctx,
            copy,
            DiscoveryOptions {
                probe_versions: ctx.probe_versions,
                size_budget: Some(ctx.size_budget),
                check_running: true,
            },
        );
    }

    let home_path = record.home.path.as_deref().map(Path::new);
    let is_default_home = record.kind == "system" && record.home.source == "default";
    let inspection = home::inspect_home_with_budget(
        &record.harness,
        &ctx.platform,
        &ctx.vars,
        &ctx.env,
        home_path,
        is_default_home,
        &ctx.pids,
        ctx.size_budget,
    );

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
    let outcome = marker::scan_folders_with_warnings(folders, &ctx.platform);
    let copies = outcome.found;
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
        warnings: outcome.warnings,
    })
}

fn find_system_copies(
    ctx: &FinderContext,
    entry: &catalog::Entry,
    opts: DiscoveryOptions,
    out: &mut Vec<InstallationRecord>,
) {
    let resolved_home = home::resolve_system_home_with_budget(
        &entry.id,
        &ctx.platform,
        &ctx.vars,
        &ctx.env,
        opts.size_budget,
    );
    let resolved_config =
        home::resolve_system_config(&entry.id, &ctx.platform, &ctx.vars, &ctx.env);
    let home_path = resolved_home.path.as_deref().map(Path::new);
    let interrupted = check_system_interrupted_lock(ctx, &entry.id);
    let running =
        opts.check_running && home::has_running_service(&entry.id, &ctx.vars, home_path, &ctx.pids);

    let extensions = exe::default_extensions_on(&entry.binary.name, &ctx.platform);
    let on_path = ctx
        .path_env
        .as_deref()
        .map(|path| exe::on_path_all_with_extensions(&entry.binary.name, path, extensions))
        .unwrap_or_default();

    let mut seen = HashSet::new();
    // Two launchers of one installation (npm's `.cmd` shim and the package's own executable; two
    // of Hermes's launchers in its home) are one copy: the first found, PATH before the catalogue.
    let mut installations = HashSet::new();
    let mut first_of_installation = |path: &Path| {
        installation_key(&entry.id, path, &ctx.platform, home_path)
            .is_none_or(|key| installations.insert(key))
    };
    // (path, on_path, bundled, shadowed_by_windows_apps)
    let mut system_copies: Vec<(PathBuf, bool, bool, bool)> = Vec::new();
    let mut windows_apps_preceded = false;

    for candidate in on_path {
        // On Windows, an old Claude Desktop `Claude.exe` in WindowsApps is not Claude Code; it
        // shadows real Claude Code copies that follow it on PATH.
        if ctx.platform == "windows"
            && entry.id == "claude_code"
            && path_contains_segment_icase(&candidate, "WindowsApps")
        {
            windows_apps_preceded = true;
            continue;
        }
        let canon = canonicalize_clean(&candidate);
        let key = normalized_key(&canon, &ctx.platform);
        if seen.insert(key) && first_of_installation(&candidate) {
            system_copies.push((candidate, true, false, windows_apps_preceded));
        }
    }

    for candidate in catalog::binary_candidates_with(&entry.id, &ctx.platform, &ctx.vars) {
        if !candidate.is_file() {
            continue;
        }
        let canon = canonicalize_clean(&candidate);
        let key = normalized_key(&canon, &ctx.platform);
        if seen.insert(key) && first_of_installation(&candidate) {
            system_copies.push((candidate, false, false, windows_apps_preceded));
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
                system_copies.push((candidate, false, true, false));
            }
        }
    }

    let non_bundled_count = system_copies.iter().filter(|(_, _, b, _)| !*b).count();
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
            marker_error: None,
        });
    }

    let methods: Vec<String> = system_copies
        .iter()
        .map(|(path, _, bundled, _)| {
            if *bundled {
                "bundled".to_string()
            } else {
                detect_method(&entry.id, path, &ctx.platform, &ctx.vars, home_path)
            }
        })
        .collect();

    let mut method_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for method in &methods {
        *method_counts.entry(method.clone()).or_insert(0) += 1;
    }

    let probed: Vec<(Option<String>, bool)> = if opts.probe_versions && system_copies.len() > 1 {
        std::thread::scope(|scope| {
            let handles: Vec<_> = system_copies
                .iter()
                .zip(methods.iter())
                .map(|((path, _, _, _), method)| {
                    scope.spawn(move || probe_copy_version(ctx, &entry.id, path, home_path, method))
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap_or((None, true)))
                .collect()
        })
    } else {
        system_copies
            .iter()
            .zip(methods.iter())
            .map(|((path, _, _, _), method)| {
                if opts.probe_versions {
                    probe_copy_version(ctx, &entry.id, path, home_path, method)
                } else if matches!(method.as_str(), "npm" | "npm_local" | "npm_v1") {
                    (exe::package_info(path).map(|info| info.version), false)
                } else {
                    (None, false)
                }
            })
            .collect()
    };

    let mut first_on_path_seen = false;
    let mut built = Vec::with_capacity(system_copies.len());

    for (((path, is_on_path, bundled, shadowed_by_windows_apps), method), (version, broken)) in
        system_copies.into_iter().zip(methods).zip(probed)
    {
        let active = !bundled && !shadowed_by_windows_apps && is_on_path && !first_on_path_seen;
        if active {
            first_on_path_seen = true;
        }
        let shadowed = !bundled && (shadowed_by_windows_apps || (first_on_path_seen && !active));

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
                marker_error: None,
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

/// The installation an executable belongs to, when two paths can name one: the npm package it
/// runs (a `.cmd` shim and the package's own binary), or, for Hermes Agent, its home, which holds
/// one installation and more than one launcher of it.
fn installation_key(
    harness: &str,
    path: &Path,
    platform: &str,
    home_path: Option<&Path>,
) -> Option<String> {
    if let Some(info) = exe::package_info(path) {
        return Some(format!("npm:{}", normalized_key(&info.dir, platform)));
    }
    let home = home_path.filter(|_| harness == "hermes")?;
    path_starts_with_clean(&canonicalize_clean(path), home, platform).then(|| {
        format!(
            "home:{}",
            normalized_key(&canonicalize_clean(home), platform)
        )
    })
}

fn find_portable_copies(
    ctx: &FinderContext,
    harness_filter: Option<&str>,
    opts: DiscoveryOptions,
    out: &mut Vec<InstallationRecord>,
    warnings: &mut Vec<String>,
) {
    let Some(reg_path) = &ctx.portables_path else {
        return;
    };
    let registry = match marker::load_registry(reg_path) {
        Ok(reg) => reg,
        Err(err) => {
            warnings.push(format!("Could not read {}: {err}", reg_path.display()));
            return;
        }
    };
    let mut seen_folders = HashSet::new();
    for reg_entry in registry.portables {
        let folder = PathBuf::from(&reg_entry.folder);
        let dedup_key = normalized_key(&canonicalize_clean(&folder), &ctx.platform);
        if !seen_folders.insert(dedup_key) {
            continue;
        }
        match marker::inspect_any_portable(&folder, &ctx.platform) {
            Some(Ok(copy)) => {
                if harness_filter.is_some_and(|want| want != copy.harness) {
                    continue;
                }
                out.push(record_from_portable(ctx, copy, opts));
            }
            Some(Err(err)) => {
                let harness = reg_entry.harness.unwrap_or_else(|| "unknown".to_string());
                if harness_filter.is_some_and(|want| want != harness) {
                    continue;
                }
                let err_text = err.to_string();
                warnings.push(format!(
                    "{}: {err_text}",
                    folder.join(marker::MARKER_FILE).display()
                ));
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
                    method: "portable".to_string(),
                    name: format!("{display} ({copy_name})"),
                    folder: Some(reg_entry.folder),
                    executable: None,
                    version: None,
                    latest_version: None,
                    home: ResolvedHome {
                        path: None,
                        source: "portable_marker".to_string(),
                        conflicts: Vec::new(),
                        unreadable_sources: vec![err_text.clone()],
                        exists: false,
                        size_bytes: 0,
                        size_approximate: false,
                        login_present: false,
                        login_note: None,
                    },
                    config: None,
                    active: false,
                    status: "broken".to_string(),
                    origin: reg_entry
                        .origin
                        .unwrap_or_else(|| "vago_portable".to_string()),
                    moved: false,
                    old_location: None,
                    interrupted_operation: None,
                    marker_error: Some(err_text),
                });
            }
            None => {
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
                        size_approximate: false,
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
                    marker_error: None,
                });
            }
        }
    }
}

fn record_from_portable(
    ctx: &FinderContext,
    copy: PortableCopy,
    opts: DiscoveryOptions,
) -> InstallationRecord {
    let display =
        catalog::entry(&copy.harness).map_or_else(|| copy.harness.clone(), |e| e.display.clone());
    let home = home::summarize_home_with_budget(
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
        opts.size_budget,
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
    let interrupted = check_lock_file(&copy.folder.join(".vago").join("lock"), &ctx.pids);
    let running = opts.check_running
        && home::has_running_service(&copy.harness, &ctx.vars, Some(&copy.home), &ctx.pids);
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
        marker_error: None,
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
            if platform == "linux"
                && (canonical.starts_with("/usr/bin") || canonical.starts_with("/bin"))
            {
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
            if platform == "linux"
                && Path::new("/etc/hermes/image-provenance.json").is_file()
                && (canonical.starts_with("/usr/bin")
                    || canonical.starts_with("/usr/local/bin")
                    || canonical.starts_with("/opt/hermes"))
            {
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

fn check_system_interrupted_lock(ctx: &FinderContext, harness: &str) -> Option<String> {
    let data_dir = ctx.vago_data_dir.as_deref()?;
    check_lock_file(
        &data_dir.join("locks").join(format!("{harness}.lock")),
        &ctx.pids,
    )
}

fn check_lock_file(lock_path: &Path, pids: &PidTable) -> Option<String> {
    let raw = match std::fs::read_to_string(lock_path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return None,
        Err(err) => {
            return Some(format!(
                "interrupted operation (unreadable lock file: {err})"
            ));
        }
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Some("interrupted operation (corrupt lock file)".to_string());
    };
    let Some(pid) = val
        .get("pid")
        .and_then(serde_json::Value::as_u64)
        .and_then(|p| u32::try_from(p).ok())
    else {
        return Some("interrupted operation (lock file missing valid pid)".to_string());
    };
    if pids.is_alive(pid) {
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
) -> Result<&'a InstallationRecord, String> {
    // 1. Exact target id match.
    if let Some(found) = installations.iter().find(|r| r.target == target) {
        return Ok(found);
    }
    // 2. Bare harness id: prefer active non-bundled system, else first non-bundled system, else placeholder.
    if catalog::entry(target).is_some() {
        let system_matches: Vec<&InstallationRecord> = installations
            .iter()
            .filter(|r| r.harness == target && r.kind == "system" && !r.bundled)
            .collect();
        if let Some(active) = system_matches.iter().find(|r| r.active) {
            return Ok(active);
        }
        if let Some(first) = system_matches.first() {
            return Ok(first);
        }
    }
    // 3. `<harness>@<method>` selector (reject ambiguity when multiple copies share a method).
    if let Some((harness, method)) = target.split_once('@') {
        let matches: Vec<&InstallationRecord> = installations
            .iter()
            .filter(|r| r.harness == harness && r.method == method && !r.bundled)
            .collect();
        match matches.as_slice() {
            [only] => return Ok(only),
            [_, _, ..] => {
                let paths: Vec<&str> = matches.iter().map(|r| r.target.as_str()).collect();
                return Err(format!(
                    "ambiguous target {target:?}: matches multiple installations ({}); pass the full executable path",
                    paths.join(", ")
                ));
            }
            [] => {}
        }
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
        return Ok(found);
    }
    // 5. Portable copy name (exact match inside `"Display (name)"`), rejecting ambiguity.
    let suffix = format!("({target})");
    let portable_matches: Vec<&InstallationRecord> = installations
        .iter()
        .filter(|r| r.kind == "portable" && r.name.ends_with(&suffix))
        .collect();
    match portable_matches.as_slice() {
        [only] => Ok(only),
        [_, _, ..] => {
            let folders: Vec<&str> = portable_matches.iter().map(|r| r.target.as_str()).collect();
            Err(format!(
                "ambiguous portable name {target:?}: matches multiple folders ({}); pass the folder path",
                folders.join(", ")
            ))
        }
        [] => Err(format!("installation not found: {target}")),
    }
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
            pids: PidTable::from_pids([]),
            portables_path: Some(root.join("vago-data").join("portables.json")),
            vago_data_dir: Some(root.join("vago-data")),
            probe_versions: false,
            version_timeout: Duration::from_secs(2),
            size_budget: None,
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

    /// One installation reached by two paths is listed once: OpenCode's npm package, whose shim and
    /// own executable both lead to it, and Hermes Agent, whose home holds two of its launchers.
    #[test]
    fn two_launchers_of_one_installation_are_one_copy() {
        let dir = TempDir::new("one-install");
        let pkg = dir
            .0
            .join("lib")
            .join("node_modules")
            .join("@opencode")
            .join("cli");
        std::fs::create_dir_all(pkg.join("bin")).unwrap();
        std::fs::create_dir_all(pkg.join("dist")).unwrap();
        std::fs::write(
            pkg.join("package.json"),
            r#"{"name":"@opencode/cli","version":"2.5.1","bin":{"opencode":"bin/opencode"}}"#,
        )
        .unwrap();
        std::fs::write(pkg.join("bin").join("opencode"), b"shim").unwrap();
        std::fs::write(pkg.join("dist").join("opencode"), b"native").unwrap();

        let hermes = dir.0.join(".hermes");
        let launcher = hermes.join("bin");
        let venv = hermes.join("hermes-agent").join("venv").join("bin");
        std::fs::create_dir_all(&launcher).unwrap();
        std::fs::create_dir_all(&venv).unwrap();
        std::fs::write(launcher.join("hermes"), b"launcher").unwrap();
        std::fs::write(venv.join("hermes"), b"venv").unwrap();
        // Another Hermes outside the home is another installation.
        let other = dir.0.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("hermes"), b"other").unwrap();

        let mut ctx = empty_ctx(&dir.0, "linux");
        ctx.path_env = Some(
            std::env::join_paths([
                pkg.join("bin").as_path(),
                pkg.join("dist").as_path(),
                launcher.as_path(),
                venv.as_path(),
                other.as_path(),
            ])
            .unwrap(),
        );
        let opencode = find_installations(&ctx, Some("opencode")).installations;
        assert_eq!(opencode.len(), 1, "{opencode:?}");
        assert!(opencode[0].active);
        assert_eq!(opencode[0].method, "npm");
        assert_eq!(
            opencode[0].executable.as_ref().map(|e| e.path.clone()),
            Some(
                canonicalize_clean(&pkg.join("bin").join("opencode"))
                    .to_string_lossy()
                    .into_owned()
            )
        );

        let hermes = find_installations(&ctx, Some("hermes")).installations;
        let paths: Vec<String> = hermes
            .iter()
            .filter_map(|r| r.executable.as_ref().map(|e| e.path.clone()))
            .collect();
        assert_eq!(
            paths,
            [launcher.join("hermes"), other.join("hermes")]
                .map(|p| canonicalize_clean(&p).to_string_lossy().into_owned()),
            "{hermes:?}"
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

        // Corrupt/truncated lock files must also be reported instead of silently ignored.
        std::fs::write(&lock_file, "{truncated").unwrap();
        let corrupt = find_installations(&ctx, Some("codex"));
        assert!(
            corrupt.installations[0]
                .interrupted_operation
                .as_deref()
                .is_some_and(|msg| msg.contains("corrupt lock file"))
        );
    }

    #[test]
    fn windows_apps_claude_alias_shadows_real_claude_copies_behind_it() {
        let dir = TempDir::new("winapps");
        let winapps = dir.0.join("Local").join("Microsoft").join("WindowsApps");
        let real_bin = dir.0.join(".local").join("bin");
        std::fs::create_dir_all(&winapps).unwrap();
        std::fs::create_dir_all(&real_bin).unwrap();
        // Match DEFAULT_WINDOWS_PATHEXT uppercase `.EXE` on case-sensitive Unix test filesystems.
        std::fs::write(winapps.join("claude.EXE"), b"desktop-alias").unwrap();
        std::fs::write(real_bin.join("claude.EXE"), b"real-cli").unwrap();

        let mut ctx = empty_ctx(&dir.0, "windows");
        ctx.path_env = Some(std::env::join_paths([winapps.as_path(), real_bin.as_path()]).unwrap());
        let list = find_installations(&ctx, Some("claude_code"));
        assert_eq!(
            list.installations.len(),
            1,
            "WindowsApps Desktop alias must not be listed as Claude Code"
        );
        assert!(!list.installations[0].active);
        assert_eq!(list.installations[0].status, "shadowed");

        // Reversed PATH order: real claude comes first -> active & ok.
        ctx.path_env = Some(std::env::join_paths([real_bin.as_path(), winapps.as_path()]).unwrap());
        let ok_list = find_installations(&ctx, Some("claude_code"));
        assert_eq!(ok_list.installations.len(), 1);
        assert!(ok_list.installations[0].active);
        assert_eq!(ok_list.installations[0].status, "ok");
    }

    #[test]
    fn surfaces_corrupt_registry_incompatible_markers_dedup_and_ambiguous_names() {
        let dir = TempDir::new("errors");
        let reg_path = dir.0.join("vago-data").join("portables.json");
        std::fs::create_dir_all(reg_path.parent().unwrap()).unwrap();
        std::fs::write(&reg_path, "{ corrupt json").unwrap();

        let ctx = empty_ctx(&dir.0, "linux");
        let bad_reg = find_installations(&ctx, None);
        assert!(
            bad_reg
                .warnings
                .iter()
                .any(|w| w.contains("portables.json")),
            "expected warning for corrupt portables.json: {:?}",
            bad_reg.warnings
        );

        // Two portables with the same name ("work") + one incompatible marker + duplicate registry entry.
        let box1 = dir.0.join("boxes").join("a");
        let box2 = dir.0.join("boxes").join("b");
        let bad_box = dir.0.join("boxes").join("future");
        std::fs::create_dir_all(box1.join("home")).unwrap();
        std::fs::create_dir_all(box2.join("home")).unwrap();
        std::fs::create_dir_all(&bad_box).unwrap();
        std::fs::write(box1.join("claude"), b"a").unwrap();
        std::fs::write(box2.join("codex"), b"b").unwrap();
        let make_marker = |harness: &str, name: &str| {
            serde_json::json!({
                "schema": "vago.portable/1",
                "requires": ["env"],
                "harness": harness,
                "name": name,
                "home": "home",
                "program": { "source": "npm", "current": "1.0.0" }
            })
            .to_string()
        };
        std::fs::write(
            box1.join(marker::MARKER_FILE),
            make_marker("claude_code", "work"),
        )
        .unwrap();
        std::fs::write(box2.join(marker::MARKER_FILE), make_marker("codex", "work")).unwrap();
        std::fs::write(
            bad_box.join(marker::MARKER_FILE),
            r#"{"schema":"vago.portable/1","requires":["future_flag"],"harness":"pi","name":"f","home":"home","program":{"source":"npm","current":"1.0.0"}}"#,
        )
        .unwrap();

        let reg_doc = serde_json::json!({
            "schema": "vago.portables/1",
            "portables": [
                { "folder": box1.to_string_lossy(), "harness": "claude_code", "name": "work" },
                { "folder": box1.to_string_lossy(), "harness": "claude_code", "name": "work" },
                { "folder": box2.to_string_lossy(), "harness": "codex", "name": "work" },
                { "folder": bad_box.to_string_lossy(), "harness": "pi", "name": "f" }
            ]
        });
        std::fs::write(&reg_path, reg_doc.to_string()).unwrap();

        let list = find_installations(&ctx, None);
        let portables: Vec<_> = list
            .installations
            .iter()
            .filter(|r| r.kind == "portable")
            .collect();
        assert_eq!(
            portables.len(),
            3,
            "duplicate box1 entry must be deduplicated"
        );
        let broken_future = portables.iter().find(|r| r.harness == "pi").unwrap();
        assert_eq!(broken_future.status, "broken");
        assert!(
            broken_future
                .marker_error
                .as_deref()
                .is_some_and(|e| e.contains("future_flag"))
        );

        let err = describe_target(&ctx, "work").unwrap_err();
        assert!(err.contains("ambiguous"), "{err}");
    }

    #[test]
    fn parallel_list_preserves_catalog_order_and_propagates_size_budget() {
        let dir = TempDir::new("parallel-order");
        std::fs::create_dir_all(dir.0.join(".claude")).unwrap();
        std::fs::write(dir.0.join(".claude").join("data.bin"), b"abcdef").unwrap();

        let mut ctx = empty_ctx(&dir.0, "linux");
        ctx.size_budget = Some(Duration::ZERO);
        let list = find_installations(&ctx, None);
        let ids: Vec<&str> = list
            .installations
            .iter()
            .map(|r| r.harness.as_str())
            .collect();
        assert_eq!(ids, catalog::HARNESS_IDS);
        assert!(list.installations[0].home.size_approximate);
    }
}
