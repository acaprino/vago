//! Multi-source home resolution, canonicalisation, and read-only home inspection.
//!
//! Inspection checks login presence by file existence only and never reads secret contents or
//! prints credential environment variable values.

use crate::catalog;
use crate::marker::{canonicalize_clean, normalized_key};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Snapshot of process and persistent user environment variables used for home resolution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvSnapshot {
    /// Current process environment variables.
    pub process: BTreeMap<String, String>,
    /// Persistent user environment (`HKCU\Environment` on Windows, login shell on macOS/Linux).
    pub persistent: BTreeMap<String, String>,
    /// Non-fatal error if the persistent environment could not be read (e.g. login shell timeout).
    pub persistent_error: Option<String>,
}

impl EnvSnapshot {
    /// Capture process and persistent environment variables on the host OS.
    #[must_use]
    pub fn from_host(platform: &str) -> Self {
        let process: BTreeMap<String, String> = std::env::vars().collect();
        let (persistent, persistent_error) = read_persistent_env(platform, &process);
        Self {
            process,
            persistent,
            persistent_error,
        }
    }

    /// Look up `name` in `process` (case-insensitive on Windows).
    #[must_use]
    pub fn process_var(&self, name: &str, platform: &str) -> Option<&str> {
        lookup_var(&self.process, name, platform)
    }

    /// Look up `name` in `persistent` (case-insensitive on Windows).
    #[must_use]
    pub fn persistent_var(&self, name: &str, platform: &str) -> Option<&str> {
        lookup_var(&self.persistent, name, platform)
    }
}

/// Another source that resolved a different home path than the winning source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeConflict {
    pub source: String,
    pub path: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Resolved home path with provenance, disagreements, size, and login presence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedHome {
    pub path: Option<String>,
    pub source: String,
    pub conflicts: Vec<HomeConflict>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreadable_sources: Vec<String>,
    pub exists: bool,
    pub size_bytes: u64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub size_approximate: bool,
    pub login_present: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_note: Option<String>,
}

/// Resolved plugin/configuration root (`config` block in `vago.installations/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedConfig {
    pub path: Option<String>,
    pub source: String,
    pub default: bool,
}

/// One known entry inside a harness home with its classification and size on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomePart {
    pub path: String,
    pub kind: String,
    pub disposable: bool,
    pub verified: bool,
    pub exists: bool,
    pub size_bytes: u64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub size_approximate: bool,
}

/// Another program sharing the same harness home.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoTenant {
    pub name: String,
    pub present: bool,
    pub impact: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
}

/// Background service associated with a harness home.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStatus {
    pub name: String,
    pub running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stop_command: Option<String>,
}

/// Detailed read-only inspection of one installation's home (for `vago describe`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeInspection {
    pub parts: Vec<HomePart>,
    /// Names (never values) of environment variables set that outrank the copy's login.
    pub credential_overrides: Vec<String>,
    pub co_tenants: Vec<CoTenant>,
    pub services: Vec<ServiceStatus>,
    pub outside_writes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hermes_profiles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hermes_active_profile: Option<String>,
}

/// Snapshot of live process IDs captured once per discovery pass so Windows and macOS never
/// spawn a subprocess per PID file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PidTable {
    live_pids: Option<HashSet<u32>>,
}

impl PidTable {
    /// Capture live PIDs once on platforms where per-PID probing spawns a subprocess
    /// (Windows `tasklist`, macOS `ps`). On Linux `/proc/<pid>` is already an O(1) stat.
    #[must_use]
    pub fn capture(platform: &str) -> Self {
        #[cfg(windows)]
        if platform == "windows" {
            return Self {
                live_pids: capture_windows_pids(),
            };
        }
        #[cfg(target_os = "macos")]
        if platform == "macos" {
            return Self {
                live_pids: capture_macos_pids(),
            };
        }
        let _ = platform;
        Self { live_pids: None }
    }

    /// Construct a deterministic PID table for tests (never spawns OS commands).
    #[must_use]
    pub fn from_pids(pids: impl IntoIterator<Item = u32>) -> Self {
        Self {
            live_pids: Some(pids.into_iter().collect()),
        }
    }

    /// Check whether `pid` is alive using the cached snapshot when available.
    #[must_use]
    pub fn is_alive(&self, pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        match &self.live_pids {
            Some(set) => set.contains(&pid),
            None => is_pid_alive(pid),
        }
    }
}

/// Resolve a system harness's home folder across all sources the harness reads, reporting any
/// disagreements after path canonicalisation.
#[must_use]
pub fn resolve_system_home(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
) -> ResolvedHome {
    resolve_system_home_options(harness, platform, vars, env, true)
}

/// Variant of [`resolve_system_home`] allowing callers to skip recursive `dir_size_bytes` walks
/// during lightweight target matching.
#[must_use]
pub fn resolve_system_home_options(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
    measure_size: bool,
) -> ResolvedHome {
    resolve_system_home_with_budget(harness, platform, vars, env, measure_size.then_some(None))
}

/// Variant of [`resolve_system_home`] with an optional time budget for the recursive size walk:
/// `None` skips measurement, `Some(None)` walks without a deadline, and `Some(Some(limit))` stops
/// early once `limit` elapses and marks `size_approximate = true`.
#[must_use]
pub fn resolve_system_home_with_budget(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
    size_budget: Option<Option<Duration>>,
) -> ResolvedHome {
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    let mut unreadable_sources = Vec::new();

    if let Some(err) = &env.persistent_error {
        unreadable_sources.push(format!("persistent environment: {err}"));
    }

    if harness == "opencode" {
        if let Some(xdg) = env.process_var("XDG_DATA_HOME", platform) {
            candidates.push((
                "environment".to_string(),
                PathBuf::from(xdg).join("opencode"),
            ));
        }
        if let Some(xdg) = env.persistent_var("XDG_DATA_HOME", platform) {
            candidates.push((
                "persistent_environment".to_string(),
                PathBuf::from(xdg).join("opencode"),
            ));
        }
    } else if let Some(var_name) = catalog::home_env(harness) {
        if let Some(val) = env.process_var(var_name, platform) {
            candidates.push(("environment".to_string(), PathBuf::from(val)));
        }
        if let Some(val) = env.persistent_var(var_name, platform) {
            candidates.push(("persistent_environment".to_string(), PathBuf::from(val)));
        }
    }

    let default_path = catalog::home_default_on(harness, platform, vars);

    // Claude Code also reads `env.CLAUDE_CONFIG_DIR` from user settings.json.
    if harness == "claude_code"
        && let Some(default_dir) = &default_path
    {
        let settings_path = default_dir.join("settings.json");
        if settings_path.is_file() {
            match read_claude_settings_env(&settings_path, "CLAUDE_CONFIG_DIR") {
                Ok(Some(val)) => {
                    candidates.push(("user_settings".to_string(), PathBuf::from(val)));
                }
                Ok(None) => {}
                Err(msg) => unreadable_sources.push(msg),
            }
        }
    }

    let (winning_source, winning_path, conflicts) =
        if let Some((first_src, first_path)) = candidates.first() {
            let first_canon = canonicalize_clean(first_path);
            let first_key = normalized_key(&first_canon, platform);
            let mut conflicts = Vec::new();
            for (src, path) in candidates.iter().skip(1) {
                let canon = canonicalize_clean(path);
                if normalized_key(&canon, platform) != first_key {
                    conflicts.push(HomeConflict {
                        source: src.clone(),
                        path: canon.to_string_lossy().into_owned(),
                    });
                }
            }
            (first_src.clone(), Some(first_canon), conflicts)
        } else if let Some(default_dir) = default_path {
            (
                "default".to_string(),
                Some(canonicalize_clean(&default_dir)),
                Vec::new(),
            )
        } else {
            ("unknown".to_string(), None, Vec::new())
        };

    summarize_home_with_budget(
        harness,
        platform,
        winning_path.as_deref(),
        winning_source,
        conflicts,
        unreadable_sources,
        &[],
        size_budget,
    )
}

/// Resolve the plugin/configuration folder (`config`) for a system harness.
#[must_use]
pub fn resolve_system_config(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
) -> Option<ResolvedConfig> {
    catalog::entry(harness)?.config.as_ref()?;
    if harness == "opencode" {
        if let Some(xdg) = env.process_var("XDG_CONFIG_HOME", platform) {
            return Some(ResolvedConfig {
                path: Some(
                    canonicalize_clean(&PathBuf::from(xdg).join("opencode"))
                        .to_string_lossy()
                        .into_owned(),
                ),
                source: "environment".to_string(),
                default: false,
            });
        }
        if let Some(xdg) = env.persistent_var("XDG_CONFIG_HOME", platform) {
            return Some(ResolvedConfig {
                path: Some(
                    canonicalize_clean(&PathBuf::from(xdg).join("opencode"))
                        .to_string_lossy()
                        .into_owned(),
                ),
                source: "persistent_environment".to_string(),
                default: false,
            });
        }
    } else if let Some(var_name) = catalog::config_env(harness) {
        if let Some(val) = env.process_var(var_name, platform) {
            return Some(ResolvedConfig {
                path: Some(
                    canonicalize_clean(Path::new(val))
                        .to_string_lossy()
                        .into_owned(),
                ),
                source: "environment".to_string(),
                default: false,
            });
        }
        if let Some(val) = env.persistent_var(var_name, platform) {
            return Some(ResolvedConfig {
                path: Some(
                    canonicalize_clean(Path::new(val))
                        .to_string_lossy()
                        .into_owned(),
                ),
                source: "persistent_environment".to_string(),
                default: false,
            });
        }
    }
    let default_path = catalog::config_default_on(harness, platform, vars)?;
    Some(ResolvedConfig {
        path: Some(
            canonicalize_clean(&default_path)
                .to_string_lossy()
                .into_owned(),
        ),
        source: "default".to_string(),
        default: true,
    })
}

/// Build a [`ResolvedHome`] for a known path (e.g. a portable copy or Mukade sandbox).
#[must_use]
pub fn summarize_home(
    harness: &str,
    platform: &str,
    home_path: Option<&Path>,
    source: String,
    conflicts: Vec<HomeConflict>,
    unreadable_sources: Vec<String>,
    extra_login_paths: &[PathBuf],
) -> ResolvedHome {
    summarize_home_options(
        harness,
        platform,
        home_path,
        source,
        conflicts,
        unreadable_sources,
        extra_login_paths,
        true,
    )
}

/// Variant of [`summarize_home`] allowing callers to skip recursive `dir_size_bytes` walks.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn summarize_home_options(
    harness: &str,
    platform: &str,
    home_path: Option<&Path>,
    source: String,
    conflicts: Vec<HomeConflict>,
    unreadable_sources: Vec<String>,
    extra_login_paths: &[PathBuf],
    measure_size: bool,
) -> ResolvedHome {
    summarize_home_with_budget(
        harness,
        platform,
        home_path,
        source,
        conflicts,
        unreadable_sources,
        extra_login_paths,
        measure_size.then_some(None),
    )
}

/// Variant of [`summarize_home`] with an optional time budget for the recursive size walk:
/// `None` skips measurement, `Some(None)` walks without a deadline, and `Some(Some(limit))` stops
/// early once `limit` elapses and marks `size_approximate = true`.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn summarize_home_with_budget(
    harness: &str,
    platform: &str,
    home_path: Option<&Path>,
    source: String,
    conflicts: Vec<HomeConflict>,
    unreadable_sources: Vec<String>,
    extra_login_paths: &[PathBuf],
    size_budget: Option<Option<Duration>>,
) -> ResolvedHome {
    let exists = home_path.is_some_and(Path::exists);
    let (size_bytes, size_approximate) = match size_budget {
        Some(budget) => home_path.map_or((0, false), |path| {
            let (mut total, approx) = dir_size_bytes_bounded(path, budget);
            // Claude Code's default home spans ~/.claude/ and ~/.claude.json beside it.
            if harness == "claude_code"
                && source == "default"
                && let Some(parent) = path.parent()
            {
                total = total.saturating_add(file_size_bytes(&parent.join(".claude.json")));
            }
            (total, approx)
        }),
        None => (0, false),
    };
    let (login_present, login_note) = detect_login(harness, platform, home_path, extra_login_paths);
    ResolvedHome {
        path: home_path.map(|p| p.to_string_lossy().into_owned()),
        source,
        conflicts,
        unreadable_sources,
        exists,
        size_bytes,
        size_approximate,
        login_present,
        login_note,
    }
}

/// Inspect a resolved home directory for `vago describe`: parts with sizes, credential-override
/// environment variable names, co-tenants, services, and writes outside the home.
#[must_use]
pub fn inspect_home(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
    home_path: Option<&Path>,
    is_default_home: bool,
) -> HomeInspection {
    inspect_home_with_pids(
        harness,
        platform,
        vars,
        env,
        home_path,
        is_default_home,
        &PidTable::default(),
    )
}

/// Inspect a resolved home directory using a pre-captured [`PidTable`].
#[must_use]
pub fn inspect_home_with_pids(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
    home_path: Option<&Path>,
    is_default_home: bool,
    pids: &PidTable,
) -> HomeInspection {
    inspect_home_with_budget(
        harness,
        platform,
        vars,
        env,
        home_path,
        is_default_home,
        pids,
        None,
    )
}

/// Inspect a resolved home directory using a pre-captured [`PidTable`] and an optional per-entry
/// time budget for recursive directory size walks.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn inspect_home_with_budget(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    env: &EnvSnapshot,
    home_path: Option<&Path>,
    is_default_home: bool,
    pids: &PidTable,
    size_budget: Option<Duration>,
) -> HomeInspection {
    let parts = home_path.map_or_else(Vec::new, |path| {
        collect_home_parts(harness, path, is_default_home, size_budget)
    });
    let credential_overrides = detect_credential_overrides(harness, platform, env);
    let (hermes_profiles, hermes_active_profile) = if harness == "hermes" {
        home_path.map_or_else(|| (Vec::new(), None), list_hermes_profiles)
    } else {
        (Vec::new(), None)
    };
    let co_tenants = detect_co_tenants(
        harness,
        platform,
        vars,
        home_path,
        &hermes_profiles,
        size_budget,
    );
    let services = detect_services(harness, vars, home_path, &hermes_profiles, pids);
    let outside_writes = outside_writes_for(harness, platform);

    HomeInspection {
        parts,
        credential_overrides,
        co_tenants,
        services,
        outside_writes,
        hermes_profiles,
        hermes_active_profile,
    }
}

/// Lightweight check for whether any background service for `harness` in `home_path` is running,
/// avoiding recursive directory size walks and co-tenant inspection.
#[must_use]
pub fn has_running_service(
    harness: &str,
    vars: &catalog::Vars,
    home_path: Option<&Path>,
    pids: &PidTable,
) -> bool {
    let hermes_profiles = if harness == "hermes" {
        home_path.map_or_else(Vec::new, |h| list_hermes_profiles(h).0)
    } else {
        Vec::new()
    };
    detect_services(harness, vars, home_path, &hermes_profiles, pids)
        .iter()
        .any(|svc| svc.running)
}

/// Environment variables to pass when running `<exe> --version` for a system copy so it writes
/// any startup logs into its resolved home rather than an unrelated default.
#[must_use]
pub fn probe_env_for_home(harness: &str, home_path: Option<&Path>) -> Vec<(String, String)> {
    let Some(home) = home_path else {
        return Vec::new();
    };
    let home_str = home.to_string_lossy().into_owned();
    if harness == "opencode" {
        // OpenCode takes XDG_DATA_HOME = parent of `<data>/opencode`.
        if let Some(parent) = home.parent() {
            return vec![(
                "XDG_DATA_HOME".to_string(),
                parent.to_string_lossy().into_owned(),
            )];
        }
        return Vec::new();
    }
    match catalog::home_env(harness) {
        Some(var) => vec![(var.to_string(), home_str)],
        None => Vec::new(),
    }
}

#[cfg(windows)]
fn is_link(ft: &std::fs::FileType) -> bool {
    use std::os::windows::fs::FileTypeExt;
    ft.is_symlink() || ft.is_symlink_dir() || ft.is_symlink_file()
}

#[cfg(not(windows))]
fn is_link(ft: &std::fs::FileType) -> bool {
    ft.is_symlink()
}

/// Compute recursive file size in bytes without following symlinks or junctions, stopping early if
/// `budget` elapses. Returns `(bytes_counted, truncated)`.
#[must_use]
pub fn dir_size_bytes_bounded(path: &Path, budget: Option<Duration>) -> (u64, bool) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (0, false);
    };
    if is_link(&meta.file_type()) {
        return (0, false);
    }
    if meta.is_file() {
        return (meta.len(), false);
    }
    if !meta.is_dir() {
        return (0, false);
    }
    let deadline = budget.and_then(|d| Instant::now().checked_add(d));
    let mut total = 0u64;
    let mut entries_seen = 0u32;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if deadline.is_some_and(|limit| Instant::now() >= limit) {
            return (total, true);
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            entries_seen = entries_seen.wrapping_add(1);
            if entries_seen & 0xff == 0 && deadline.is_some_and(|limit| Instant::now() >= limit) {
                return (total, true);
            }
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if is_link(&ft) {
                continue;
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file()
                && let Ok(entry_meta) = entry.metadata()
            {
                total = total.saturating_add(entry_meta.len());
            }
        }
    }
    (total, false)
}

/// Compute recursive file size in bytes without following symlinks or junctions.
#[must_use]
pub fn dir_size_bytes(path: &Path) -> u64 {
    dir_size_bytes_bounded(path, None).0
}

fn file_size_bytes(path: &Path) -> u64 {
    std::fs::symlink_metadata(path)
        .ok()
        .filter(|meta| meta.is_file())
        .map_or(0, |meta| meta.len())
}

fn detect_login(
    harness: &str,
    platform: &str,
    home_path: Option<&Path>,
    extra_login_paths: &[PathBuf],
) -> (bool, Option<String>) {
    if extra_login_paths.iter().any(|path| path.is_file()) {
        return (true, None);
    }
    let Some(home) = home_path else {
        return (false, None);
    };
    match harness {
        "claude_code" => {
            let file_present = home.join(".credentials.json").is_file();
            let note =
                (platform == "macos").then(|| "macOS Keychain (not read by Vago)".to_string());
            (file_present, note)
        }
        "codex" => {
            let file_present = home.join("auth.json").is_file();
            let note = (!file_present)
                .then(|| "may also be stored in the OS credential store".to_string());
            (file_present, note)
        }
        "opencode" => {
            let v1 = home.join("auth.json").is_file();
            let db = home.join("opencode.db").is_file();
            let note = (!v1 && db).then(|| {
                "OpenCode 2 stores credentials inside opencode.db (not opened by finder)"
                    .to_string()
            });
            (v1, note)
        }
        "pi" => (
            home.join("auth.json").is_file() || home.join("mcp-auth.json").is_file(),
            None,
        ),
        "hermes" => (
            home.join("auth.json").is_file() || home.join(".env").is_file(),
            None,
        ),
        "deepseek_harness" => (
            home.join(".credentials.yaml").is_file() || home.join(".env").is_file(),
            None,
        ),
        "antigravity" => (
            false,
            Some("stored in the OS keyring, shared by every copy (not read by Vago)".to_string()),
        ),
        _ => (false, None),
    }
}

fn collect_home_parts(
    harness: &str,
    home: &Path,
    is_default_home: bool,
    size_budget: Option<Duration>,
) -> Vec<HomePart> {
    let specs: &[(&str, &str, bool, bool)] = match harness {
        "claude_code" => &[
            (".credentials.json", "login", false, true),
            ("settings.json", "config", false, true),
            ("projects", "sessions", false, true),
            ("plugins", "plugins", false, true),
            ("local", "program", false, true),
            ("debug", "log", true, true),
            ("shell-snapshots", "cache", true, true),
            ("child-logs", "log", true, true),
            ("logs", "log", true, true),
            ("image-cache", "cache", true, true),
            ("plans", "history", true, true),
            ("todos", "history", true, true),
            ("backups", "history", true, true),
            ("downloads", "history", true, true),
        ],
        "codex" => &[
            ("auth.json", "login", false, true),
            (".sandbox-secrets", "login", false, true),
            ("config.toml", "config", false, true),
            ("sessions", "sessions", false, true),
            ("archived_sessions", "sessions", false, true),
            ("sqlite/codex.db", "state", false, true),
            ("packages/standalone", "program", false, true),
            ("packages/app-server-daemon", "program", false, false),
            ("plugins", "plugins", false, true),
            ("log", "log", true, true),
            (".sandbox", "log", true, true),
            ("version.json", "cache", true, true),
        ],
        "opencode" => &[
            ("auth.json", "login", false, true),
            ("opencode.db", "sessions", false, true),
            ("log", "log", true, true),
            ("shell", "state", false, true),
        ],
        "pi" => &[
            ("auth.json", "login", false, true),
            ("mcp-auth.json", "login", false, true),
            ("settings.json", "config", false, true),
            ("sessions", "sessions", false, true),
            ("extensions", "plugins", false, true),
            ("skills", "plugins", false, true),
            ("bin", "program", false, true),
            ("install", "program", false, true),
            ("win-git-bash", "program", false, true),
            ("tmp/extensions", "cache", true, true),
            ("install/staging", "temp", true, true),
        ],
        "hermes" => &[
            ("auth.json", "login", false, true),
            (".env", "login", false, true),
            ("config.yaml", "config", false, true),
            ("state.db", "sessions", false, true),
            ("profiles", "sessions", false, true),
            ("hermes-agent", "program", false, true),
            ("bin", "program", false, true),
            ("installs", "program", false, true),
            ("tools", "program", false, true),
            ("logs", "log", true, true),
            ("cache", "cache", true, true),
        ],
        "deepseek_harness" => &[
            (".credentials.yaml", "login", false, true),
            (".env", "login", false, true),
            ("cordis.patch.yml", "config", false, true),
            ("sessions", "sessions", false, true),
            ("profiles", "config", false, true),
            ("skills", "plugins", false, true),
        ],
        "antigravity" => &[
            ("builtin", "program", false, false),
            ("brain", "sessions", false, true),
            ("plugin_data", "state", false, true),
            ("cache/projects.json", "state", false, true),
            ("cache/last_conversations.json", "cache", true, true),
            ("updater", "cache", true, true),
        ],
        _ => &[],
    };

    let mut out = Vec::with_capacity(specs.len() + 1);
    if harness == "claude_code"
        && is_default_home
        && let Some(parent) = home.parent()
    {
        let sidecar = parent.join(".claude.json");
        out.push(HomePart {
            path: sidecar.to_string_lossy().into_owned(),
            kind: "config".to_string(),
            disposable: false,
            verified: true,
            exists: sidecar.exists(),
            size_bytes: file_size_bytes(&sidecar),
            size_approximate: false,
        });
    }
    for (rel, kind, disposable, verified) in specs {
        let full = home.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        let exists = full.exists();
        let (size_bytes, size_approximate) = if exists {
            dir_size_bytes_bounded(&full, size_budget)
        } else {
            (0, false)
        };
        out.push(HomePart {
            path: full.to_string_lossy().into_owned(),
            kind: (*kind).to_string(),
            disposable: *disposable,
            verified: *verified,
            exists,
            size_bytes,
            size_approximate,
        });
    }
    out
}

fn detect_credential_overrides(harness: &str, platform: &str, env: &EnvSnapshot) -> Vec<String> {
    let vars: &[&str] = match harness {
        "claude_code" => &[
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
            "CLAUDE_CODE_USE_FOUNDRY",
            "ANTHROPIC_PROFILE",
            "CLAUDE_CODE_PLUGIN_CACHE_DIR",
            "CLAUDE_CODE_PLUGIN_SEED_DIR",
            "CLAUDE_CODE_DEBUG_LOGS_DIR",
        ],
        "codex" => &["OPENAI_API_KEY", "CODEX_API_KEY", "CODEX_SQLITE_HOME"],
        "opencode" => &[
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "OPENCODE_CONFIG_DIR",
            "OPENCODE_DB",
        ],
        "pi" => &[
            "ANTHROPIC_API_KEY",
            "OPENAI_API_KEY",
            "OPENROUTER_API_KEY",
            "PI_CODING_AGENT_SESSION_DIR",
        ],
        "hermes" => &["OPENROUTER_API_KEY", "NOUS_API_KEY", "OPENAI_API_KEY"],
        "deepseek_harness" => &["DEEPSEEK_API_KEY", "DEEPSEEK_BASE_URL"],
        "antigravity" => &["GEMINI_API_KEY", "AGY_ADC_AUTH"],
        _ => &[],
    };
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for var in vars {
        if (env.process_var(var, platform).is_some() || env.persistent_var(var, platform).is_some())
            && seen.insert(*var)
        {
            found.push((*var).to_string());
        }
    }
    found
}

fn list_hermes_profiles(home: &Path) -> (Vec<String>, Option<String>) {
    let active = std::fs::read_to_string(home.join("active_profile"))
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());
    let profiles_dir = home.join("profiles");
    let mut profiles = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&profiles_dir) {
        for entry in entries.filter_map(Result::ok) {
            if entry.file_type().ok().is_some_and(|ft| ft.is_dir())
                && let Some(name) = entry.file_name().to_str()
            {
                profiles.push(name.to_string());
            }
        }
    }
    profiles.sort();
    (profiles, active)
}

fn detect_co_tenants(
    harness: &str,
    platform: &str,
    vars: &catalog::Vars,
    home_path: Option<&Path>,
    hermes_profiles: &[String],
    size_budget: Option<Duration>,
) -> Vec<CoTenant> {
    let mut out = Vec::new();
    match harness {
        "claude_code" => {
            let vscode_present = vars
                .home
                .as_deref()
                .is_some_and(|h| has_vscode_claude_extension(h, platform));
            out.push(CoTenant {
                name: "VS Code Claude Code extension".to_string(),
                present: vscode_present,
                impact: "Shares ~/.claude configuration, login and sessions".to_string(),
                size_bytes: None,
            });
            out.push(CoTenant {
                name: "Claude Desktop / JetBrains plugin".to_string(),
                present: false,
                impact: "Recreates ~/.claude and shares user settings when installed".to_string(),
                size_bytes: None,
            });
        }
        "codex" => {
            let desktop_db = home_path.map(|h| h.join("sqlite").join("codex.db"));
            let present = desktop_db.as_deref().is_some_and(Path::is_file);
            let size = desktop_db
                .as_deref()
                .filter(|p| p.is_file())
                .map(file_size_bytes);
            out.push(CoTenant {
                name: "Codex Desktop app".to_string(),
                present,
                impact: "Shares CODEX_HOME, threads and sqlite/codex.db".to_string(),
                size_bytes: size,
            });
        }
        "deepseek_harness" => {
            let desktop_dir = if platform == "windows" {
                vars.app_data
                    .as_deref()
                    .map(|p| p.join("@deepseek-ai").join("dsh-desktop"))
            } else if platform == "macos" {
                vars.home
                    .as_deref()
                    .map(|h| h.join("Library/Application Support/@deepseek-ai/dsh-desktop"))
            } else {
                None
            };
            let desktop_profile = home_path.map(|h| h.join("profiles").join("desktop"));
            let present = desktop_dir.as_deref().is_some_and(Path::exists)
                || desktop_profile.as_deref().is_some_and(Path::exists);
            let size = desktop_profile
                .as_deref()
                .filter(|p| p.exists())
                .map(|p| dir_size_bytes_bounded(p, size_budget).0);
            out.push(CoTenant {
                name: "DeepSeek Harness Desktop app".to_string(),
                present,
                impact: "Shares ~/.dsh (desktop profile and shared CLI state)".to_string(),
                size_bytes: size,
            });
        }
        "antigravity" => {
            let ide_dir = vars
                .home
                .as_deref()
                .map(|h| h.join(".gemini").join("antigravity"));
            let shared_cfg = vars
                .home
                .as_deref()
                .map(|h| h.join(".gemini").join("config"));
            out.push(CoTenant {
                name: "Antigravity IDE / App".to_string(),
                present: ide_dir.as_deref().is_some_and(Path::exists)
                    || shared_cfg.as_deref().is_some_and(Path::exists),
                impact:
                    "Owns ~/.gemini/antigravity and shares ~/.gemini/config (never reset by Vago)"
                        .to_string(),
                size_bytes: ide_dir
                    .as_deref()
                    .filter(|p| p.exists())
                    .map(|p| dir_size_bytes_bounded(p, size_budget).0),
            });
        }
        "hermes" => {
            for profile in hermes_profiles {
                let dir = home_path.map(|h| h.join("profiles").join(profile));
                let size = dir
                    .as_deref()
                    .filter(|p| p.exists())
                    .map(|p| dir_size_bytes_bounded(p, size_budget).0);
                out.push(CoTenant {
                    name: format!("Hermes profile '{profile}'"),
                    present: true,
                    impact: "Named profile home inside root HERMES_HOME with its own state.db and gateway".to_string(),
                    size_bytes: size,
                });
            }
        }
        _ => {}
    }
    out
}

fn detect_services(
    harness: &str,
    vars: &catalog::Vars,
    home_path: Option<&Path>,
    hermes_profiles: &[String],
    pids: &PidTable,
) -> Vec<ServiceStatus> {
    let mut out = Vec::new();
    match harness {
        "claude_code" => {
            let pid = home_path.and_then(|h| find_claude_session_pid(h, pids));
            out.push(ServiceStatus {
                name: "claude --bg sessions / claude remote-control".to_string(),
                running: pid.is_some(),
                pid,
                stop_command: None,
            });
        }
        "codex" => {
            let pid = home_path.and_then(|h| {
                read_live_pid(
                    &h.join("app-server-daemon").join("app-server-updater.pid"),
                    pids,
                )
            });
            out.push(ServiceStatus {
                name: "codex app-server daemon".to_string(),
                running: pid.is_some(),
                pid,
                stop_command: None,
            });
        }
        "opencode" => {
            let state_file = vars.home.as_deref().map(|h| {
                h.join(".local")
                    .join("state")
                    .join("opencode")
                    .join("service.json")
            });
            let pid = state_file
                .as_deref()
                .and_then(|path| read_json_pid(path, pids));
            out.push(ServiceStatus {
                name: "opencode serve --service".to_string(),
                running: pid.is_some(),
                pid,
                stop_command: Some("opencode service stop".to_string()),
            });
        }
        "hermes" => {
            let root_pid = home_path.and_then(|h| read_live_pid(&h.join("gateway.pid"), pids));
            out.push(ServiceStatus {
                name: "hermes gateway (root)".to_string(),
                running: root_pid.is_some(),
                pid: root_pid,
                stop_command: Some("hermes gateway stop".to_string()),
            });
            for profile in hermes_profiles {
                let p_pid = home_path.and_then(|h| {
                    read_live_pid(&h.join("profiles").join(profile).join("gateway.pid"), pids)
                });
                out.push(ServiceStatus {
                    name: format!("hermes gateway (profile {profile})"),
                    running: p_pid.is_some(),
                    pid: p_pid,
                    stop_command: Some(format!("hermes -p {profile} gateway stop")),
                });
            }
        }
        "antigravity" => {
            out.push(ServiceStatus {
                name: "agy remote-control".to_string(),
                running: false,
                pid: None,
                stop_command: Some("agy remote-control stop".to_string()),
            });
        }
        _ => {}
    }
    out
}

fn outside_writes_for(harness: &str, platform: &str) -> Vec<String> {
    match harness {
        "claude_code" => {
            let mut list = vec![
                "~/.claude/child-logs/ (remote-control logs stay in default ~/.claude)".to_string(),
                "~/.config/anthropic or %APPDATA%\\Anthropic (keyless Console sign-ins)"
                    .to_string(),
            ];
            if platform == "windows" {
                list.push("%LOCALAPPDATA%\\claude-cli-nodejs\\Cache (MCP server logs)".to_string());
            } else if platform == "macos" {
                list.push("macOS Keychain (login credentials)".to_string());
            }
            list
        }
        "codex" => {
            let mut list = vec![
                "~/.agents/skills (read without switch)".to_string(),
                "OS credential store (Codex Auth / Codex MCP Credentials when keyring store is active)".to_string(),
            ];
            if platform == "windows" {
                list.push("%USERPROFILE%\\.sbx-denybin (Windows sandbox stubs)".to_string());
            }
            list
        }
        "opencode" => vec![
            "~/.agents/skills (unless OPENCODE_TEST_HOME is set)".to_string(),
            "~/.claude skills (unless OPENCODE_DISABLE_CLAUDE_CODE=1)".to_string(),
            "Shared background service port (28894 Windows / 49374 POSIX) unless --standalone"
                .to_string(),
        ],
        "pi" => vec!["~/.agents/skills (unless --no-skills or HOME redirected)".to_string()],
        "hermes" => vec![
            "$XDG_STATE_HOME/hermes/gateway-locks (unless HERMES_GATEWAY_LOCK_DIR is set)"
                .to_string(),
            "~/.agents/skills (if configured in skills.external_dirs)".to_string(),
        ],
        "deepseek_harness" => vec!["~/.agents/skills and ~/.agents/AGENTS.md".to_string()],
        "antigravity" => vec![
            "OS keyring login (shared across every copy)".to_string(),
            "~/.gemini/config (shared with Antigravity IDE / App)".to_string(),
        ],
        _ => Vec::new(),
    }
}

pub(crate) fn has_vscode_claude_extension(home: &Path, platform: &str) -> bool {
    !find_vscode_claude_binaries(home, platform).is_empty()
}

/// Find private Claude Code binaries bundled inside VS Code / VS Code Insiders extensions.
#[must_use]
pub fn find_vscode_claude_binaries(home: &Path, platform: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let binary = if platform == "windows" {
        "claude.exe"
    } else {
        "claude"
    };
    for ext_root in [
        home.join(".vscode").join("extensions"),
        home.join(".vscode-insiders").join("extensions"),
    ] {
        let Ok(entries) = std::fs::read_dir(&ext_root) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name();
                let lower = name.to_string_lossy().to_ascii_lowercase();
                if lower.starts_with("anthropic.claude-code-")
                    && entry.file_type().ok().is_some_and(|ft| ft.is_dir())
                {
                    Some(entry.path())
                } else {
                    None
                }
            })
            .collect();
        dirs.sort();
        for dir in dirs {
            for candidate in [
                dir.join("resources").join("native-binary").join(binary),
                dir.join("bin").join(binary),
            ] {
                if candidate.is_file() {
                    found.push(candidate);
                }
            }
        }
    }
    found
}

fn find_claude_session_pid(home: &Path, pids: &PidTable) -> Option<u32> {
    let sessions_dir = home.join("sessions");
    let entries = std::fs::read_dir(&sessions_dir).ok()?;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && let Ok(pid) = stem.parse::<u32>()
            && pids.is_alive(pid)
        {
            return Some(pid);
        }
    }
    None
}

fn read_live_pid(path: &Path, pids: &PidTable) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    let pid: u32 = text.trim().parse().ok()?;
    pids.is_alive(pid).then_some(pid)
}

fn read_json_pid(path: &Path, pids: &PidTable) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&text).ok()?;
    let pid = val.get("pid").and_then(serde_json::Value::as_u64)?;
    let pid = u32::try_from(pid).ok()?;
    pids.is_alive(pid).then_some(pid)
}

/// Check whether `pid` currently exists on the host OS without opening handles into it.
#[must_use]
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        Path::new("/proc").join(pid.to_string()).exists()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let filter = format!("PID eq {pid}");
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        run_with_timeout_output(cmd, Duration::from_secs(5))
            .ok()
            .is_some_and(|out| out.success && parse_tasklist_csv_pids(&out.stdout).contains(&pid))
    }
}

#[cfg(windows)]
fn capture_windows_pids() -> Option<HashSet<u32>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("tasklist");
    cmd.args(["/NH", "/FO", "CSV"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    run_with_timeout_output(cmd, Duration::from_secs(8))
        .ok()
        .filter(|out| out.success)
        .map(|out| parse_tasklist_csv_pids(&out.stdout))
}

#[cfg(target_os = "macos")]
fn capture_macos_pids() -> Option<HashSet<u32>> {
    let mut cmd = Command::new("ps");
    cmd.args(["-e", "-o", "pid="])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    run_with_timeout_output(cmd, Duration::from_secs(3))
        .ok()
        .filter(|out| out.success)
        .map(|out| parse_ps_pids(&out.stdout))
}

/// Parse PIDs from Windows `tasklist /NH /FO CSV` output (`"image.exe","1234",...`).
#[must_use]
pub fn parse_tasklist_csv_pids(output: &str) -> HashSet<u32> {
    let mut pids = HashSet::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('"') {
            continue;
        }
        let mut fields = trimmed.split("\",\"");
        let _image = fields.next();
        if let Some(pid_field) = fields.next()
            && let Ok(pid) = pid_field.trim_matches('"').parse::<u32>()
        {
            pids.insert(pid);
        }
    }
    pids
}

/// Parse PIDs from Unix `ps -e -o pid=` output.
#[must_use]
pub fn parse_ps_pids(output: &str) -> HashSet<u32> {
    output
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .collect()
}

fn read_claude_settings_env(path: &Path, key: &str) -> Result<Option<String>, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|err| format!("{} could not be read: {err}", path.display()))?;
    let json: serde_json::Value = serde_json::from_str(&raw)
        .map_err(|err| format!("{} is not valid JSON: {err}", path.display()))?;
    let val = json
        .get("env")
        .and_then(|env| env.get(key))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(val)
}

fn lookup_var<'a>(
    map: &'a BTreeMap<String, String>,
    name: &str,
    platform: &str,
) -> Option<&'a str> {
    if let Some(val) = map.get(name).filter(|v| !v.is_empty()) {
        return Some(val.as_str());
    }
    if platform == "windows" {
        return map
            .iter()
            .find(|(k, v)| k.eq_ignore_ascii_case(name) && !v.is_empty())
            .map(|(_, v)| v.as_str());
    }
    None
}

fn read_persistent_env(
    platform: &str,
    process: &BTreeMap<String, String>,
) -> (BTreeMap<String, String>, Option<String>) {
    if platform == "windows" {
        read_windows_hkcu_env(process)
    } else {
        read_unix_login_shell_env()
    }
}

#[cfg(windows)]
fn read_windows_hkcu_env(
    process: &BTreeMap<String, String>,
) -> (BTreeMap<String, String>, Option<String>) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("reg.exe");
    cmd.args(["query", r"HKCU\Environment"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    match run_with_timeout_output(cmd, Duration::from_secs(3)) {
        Ok(out) if out.success => (parse_reg_query_env_with(&out.stdout, process), None),
        Ok(out) => (
            BTreeMap::new(),
            classify_reg_query_error(&out.stderr, out.exit_code),
        ),
        Err(err) => (BTreeMap::new(), Some(err)),
    }
}

#[cfg(not(windows))]
fn read_windows_hkcu_env(
    _process: &BTreeMap<String, String>,
) -> (BTreeMap<String, String>, Option<String>) {
    (BTreeMap::new(), None)
}

#[cfg(not(windows))]
fn read_unix_login_shell_env() -> (BTreeMap<String, String>, Option<String>) {
    let Ok(shell) = std::env::var("SHELL") else {
        return (BTreeMap::new(), None);
    };
    if shell.trim().is_empty() {
        return (BTreeMap::new(), None);
    }
    let mut cmd = Command::new(shell);
    cmd.args(["-lic", "env"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match run_with_timeout_output(cmd, Duration::from_secs(3)) {
        Ok(out) if out.success => (parse_unix_env_lines(&out.stdout), None),
        Ok(out) => {
            let detail = out.stderr.trim();
            let msg = if detail.is_empty() {
                format!(
                    "exited with {}",
                    out.exit_code
                        .map_or_else(|| "signal".to_string(), |c| c.to_string())
                )
            } else {
                detail.to_string()
            };
            (BTreeMap::new(), Some(msg))
        }
        Err(err) => (BTreeMap::new(), Some(err)),
    }
}

#[cfg(windows)]
fn read_unix_login_shell_env() -> (BTreeMap<String, String>, Option<String>) {
    (BTreeMap::new(), None)
}

/// Distinguish an absent/empty `HKCU\Environment` registry key (`None`) from real read errors.
#[must_use]
pub fn classify_reg_query_error(stderr: &str, exit_code: Option<i32>) -> Option<String> {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("unable to find") || lower.contains("not find") {
        return None;
    }
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        Some(format!(
            "exited with {}",
            exit_code.map_or_else(|| "signal".to_string(), |c| c.to_string())
        ))
    } else {
        Some(trimmed.to_string())
    }
}

struct CommandOutput {
    success: bool,
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn spawn_capped_reader(
    mut pipe: impl std::io::Read + Send + 'static,
    max_bytes: usize,
) -> (
    std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    std::thread::JoinHandle<()>,
) {
    let buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&buf);
    let handle = std::thread::spawn(move || {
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
                }
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });
    (buf, handle)
}

fn take_bounded(
    buf: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
    handle: std::thread::JoinHandle<()>,
    drain_limit: Instant,
) -> Vec<u8> {
    while !handle.is_finished() && Instant::now() < drain_limit {
        std::thread::sleep(Duration::from_millis(10));
    }
    buf.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn run_with_timeout_output(mut cmd: Command, timeout: Duration) -> Result<CommandOutput, String> {
    const MAX_CAPTURE_BYTES: usize = 2 * 1024 * 1024;
    let mut child = cmd
        .spawn()
        .map_err(|err| format!("failed to spawn helper command: {err}"))?;
    let stdout = child
        .stdout
        .take()
        .map(|p| spawn_capped_reader(p, MAX_CAPTURE_BYTES));
    let stderr = child
        .stderr
        .take()
        .map(|p| spawn_capped_reader(p, 64 * 1024));

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("timed out after {} s", timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(err.to_string());
            }
        }
    };
    let drain_limit = Instant::now() + Duration::from_secs(1);
    let out_bytes = stdout
        .map(|(b, h)| take_bounded(b, h, drain_limit))
        .unwrap_or_default();
    let err_bytes = stderr
        .map(|(b, h)| take_bounded(b, h, drain_limit))
        .unwrap_or_default();
    Ok(CommandOutput {
        success: status.success(),
        exit_code: status.code(),
        stdout: String::from_utf8_lossy(&out_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&err_bytes).into_owned(),
    })
}

/// Parse `reg.exe query HKCU\Environment` output lines into a map, expanding `%VAR%` inside
/// `REG_EXPAND_SZ` values using `env_vars`.
#[must_use]
pub fn parse_reg_query_env_with(
    output: &str,
    env_vars: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("HKEY_") {
            continue;
        }
        // Format: `<Name>    REG_SZ|REG_EXPAND_SZ    <Value>`
        let Some((name, rest)) = trimmed.split_once("    ") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some((reg_type, value)) = rest.split_once("    ") else {
            continue;
        };
        let reg_type = reg_type.trim();
        if matches!(reg_type, "REG_SZ" | "REG_EXPAND_SZ") {
            let value = value.trim();
            if !value.is_empty() {
                let final_val = if reg_type == "REG_EXPAND_SZ" {
                    expand_windows_percent_vars(value, env_vars)
                } else {
                    value.to_string()
                };
                map.insert(name.trim().to_string(), final_val);
            }
        }
    }
    map
}

/// Parse `reg.exe query HKCU\Environment` output lines into a map.
#[must_use]
pub fn parse_reg_query_env(output: &str) -> BTreeMap<String, String> {
    let process: BTreeMap<String, String> = std::env::vars().collect();
    parse_reg_query_env_with(output, &process)
}

fn expand_windows_percent_vars(value: &str, env_vars: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some((before, after_start)) = rest.split_once('%') {
        out.push_str(before);
        if let Some((var_name, after_end)) = after_start.split_once('%') {
            if !var_name.is_empty()
                && let Some(expanded) = lookup_var(env_vars, var_name, "windows")
            {
                out.push_str(expanded);
            } else {
                out.push('%');
                out.push_str(var_name);
                out.push('%');
            }
            rest = after_end;
        } else {
            out.push('%');
            out.push_str(after_start);
            return out;
        }
    }
    out.push_str(rest);
    out
}

/// Parse `env` output (`KEY=VALUE` lines) into a map.
#[must_use]
pub fn parse_unix_env_lines(output: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in output.lines() {
        if let Some((key, value)) = line.split_once('=')
            && !key.is_empty()
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !value.is_empty()
        {
            map.insert(key.to_string(), value.to_string());
        }
    }
    map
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
                .join(format!("vago-core-home-{tag}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn resolves_home_conflicts_across_process_persistent_and_claude_settings() {
        let dir = TempDir::new("conflict");
        let default_claude = dir.0.join(".claude");
        let proc_dir = dir.0.join("from-process");
        let persist_dir = dir.0.join("from-persistent");
        let settings_dir = dir.0.join("from-settings");
        std::fs::create_dir_all(&default_claude).unwrap();
        std::fs::create_dir_all(&proc_dir).unwrap();
        std::fs::create_dir_all(&persist_dir).unwrap();
        std::fs::create_dir_all(&settings_dir).unwrap();

        std::fs::write(
            default_claude.join("settings.json"),
            serde_json::json!({ "env": { "CLAUDE_CONFIG_DIR": settings_dir.to_string_lossy() } })
                .to_string(),
        )
        .unwrap();

        let vars = catalog::Vars {
            home: Some(dir.0.clone()),
            ..Default::default()
        };
        let mut env = EnvSnapshot::default();
        env.process.insert(
            "CLAUDE_CONFIG_DIR".to_string(),
            proc_dir.to_string_lossy().into_owned(),
        );
        env.persistent.insert(
            "CLAUDE_CONFIG_DIR".to_string(),
            persist_dir.to_string_lossy().into_owned(),
        );

        let resolved = resolve_system_home("claude_code", "linux", &vars, &env);
        assert_eq!(resolved.source, "environment");
        assert_eq!(
            resolved.path.as_deref(),
            Some(canonicalize_clean(&proc_dir).to_string_lossy().as_ref())
        );
        assert_eq!(resolved.conflicts.len(), 2);
        assert_eq!(resolved.conflicts[0].source, "persistent_environment");
        assert_eq!(resolved.conflicts[1].source, "user_settings");
    }

    #[test]
    fn parses_windows_registry_and_unix_env_outputs() {
        let reg = "\r\nHKEY_CURRENT_USER\\Environment\r\n    CODEX_HOME    REG_SZ    D:\\Homes\\codex\r\n    PATH    REG_EXPAND_SZ    C:\\Bin\r\n";
        let parsed = parse_reg_query_env(reg);
        assert_eq!(
            parsed.get("CODEX_HOME").map(String::as_str),
            Some(r"D:\Homes\codex")
        );
        assert_eq!(parsed.get("PATH").map(String::as_str), Some(r"C:\Bin"));

        let unix = "ignored banner\nCLAUDE_CONFIG_DIR=/tmp/c\nEMPTY=\n";
        let parsed_unix = parse_unix_env_lines(unix);
        assert_eq!(
            parsed_unix.get("CLAUDE_CONFIG_DIR").map(String::as_str),
            Some("/tmp/c")
        );
        assert!(!parsed_unix.contains_key("EMPTY"));
    }

    #[test]
    fn inspect_reports_credential_override_names_never_values_and_sizes() {
        let dir = TempDir::new("inspect");
        let home = dir.0.join(".claude");
        std::fs::create_dir_all(home.join("debug")).unwrap();
        std::fs::write(home.join(".credentials.json"), "super-secret-token").unwrap();
        std::fs::write(home.join("debug").join("run.log"), "1234567890").unwrap();
        std::fs::write(dir.0.join(".claude.json"), "{}").unwrap();

        let vars = catalog::Vars {
            home: Some(dir.0.clone()),
            ..Default::default()
        };
        let mut env = EnvSnapshot::default();
        env.process
            .insert("ANTHROPIC_API_KEY".to_string(), "sk-ant-secret".to_string());

        let resolved = resolve_system_home("claude_code", "linux", &vars, &env);
        assert!(resolved.login_present);
        assert!(resolved.size_bytes >= 30);

        let inspection = inspect_home("claude_code", "linux", &vars, &env, Some(&home), true);
        assert_eq!(inspection.credential_overrides, vec!["ANTHROPIC_API_KEY"]);
        let debug_part = inspection
            .parts
            .iter()
            .find(|p| p.path.ends_with("debug"))
            .unwrap();
        assert!(debug_part.disposable);
        assert!(debug_part.verified);
        assert_eq!(debug_part.size_bytes, 10);
    }

    #[test]
    fn expands_windows_reg_expand_sz_and_classifies_empty_registry_key() {
        let reg = "HKEY_CURRENT_USER\\Environment\r\n    CODEX_HOME    REG_EXPAND_SZ    %USERPROFILE%\\.codex\r\n    RAW_VAL    REG_SZ    %USERPROFILE%\\literal\r\n";
        let mut proc_env = BTreeMap::new();
        proc_env.insert("USERPROFILE".to_string(), r"C:\Users\Alice".to_string());
        let parsed = parse_reg_query_env_with(reg, &proc_env);
        assert_eq!(
            parsed.get("CODEX_HOME").map(String::as_str),
            Some(r"C:\Users\Alice\.codex")
        );
        assert_eq!(
            parsed.get("RAW_VAL").map(String::as_str),
            Some(r"%USERPROFILE%\literal")
        );

        assert_eq!(
            classify_reg_query_error(
                "ERROR: The system was unable to find the specified registry key or value.",
                Some(1)
            ),
            None
        );
        assert!(classify_reg_query_error("ERROR: Access is denied.", Some(1)).is_some());
    }

    #[test]
    fn parses_tasklist_csv_and_uses_platform_for_vscode_extension() {
        let csv = "\"claude.exe\",\"4242\",\"Console\",\"1\",\"45,120 K\"\r\n\"node.exe\",\"100\",\"Console\",\"1\",\"10 K\"\r\n";
        let pids = parse_tasklist_csv_pids(csv);
        assert!(pids.contains(&4242));
        assert!(pids.contains(&100));
        assert!(!pids.contains(&999));

        let table = PidTable::from_pids([4242]);
        assert!(table.is_alive(4242));
        assert!(!table.is_alive(100));
        assert!(!table.is_alive(0));

        let dir = TempDir::new("vscode-plat");
        let win_bin = dir
            .0
            .join(".vscode")
            .join("extensions")
            .join("anthropic.claude-code-2.1.0")
            .join("bin")
            .join("claude.exe");
        std::fs::create_dir_all(win_bin.parent().unwrap()).unwrap();
        std::fs::write(&win_bin, b"win").unwrap();
        assert!(has_vscode_claude_extension(&dir.0, "windows"));
        assert!(!has_vscode_claude_extension(&dir.0, "linux"));
    }

    #[test]
    fn dir_size_bytes_bounded_counts_files_and_marks_expired_budget_approximate() {
        let dir = TempDir::new("bounded-size");
        std::fs::create_dir_all(dir.0.join("nested")).unwrap();
        std::fs::write(dir.0.join("a.bin"), b"12345").unwrap();
        std::fs::write(dir.0.join("nested").join("b.bin"), b"67890").unwrap();

        let (exact, approx) = dir_size_bytes_bounded(&dir.0, None);
        assert_eq!(exact, 10);
        assert!(!approx);

        let (_, expired) = dir_size_bytes_bounded(&dir.0, Some(Duration::ZERO));
        assert!(expired);

        let summary = summarize_home_with_budget(
            "codex",
            "linux",
            Some(&dir.0),
            "default".to_string(),
            Vec::new(),
            Vec::new(),
            &[],
            Some(Some(Duration::ZERO)),
        );
        assert!(summary.size_approximate);
        let serialized = serde_json::to_string(&summary).unwrap();
        assert!(
            serialized.contains("\"size_approximate\":true"),
            "{serialized}"
        );

        let exact_summary = summarize_home_with_budget(
            "codex",
            "linux",
            Some(&dir.0),
            "default".to_string(),
            Vec::new(),
            Vec::new(),
            &[],
            Some(None),
        );
        assert!(!exact_summary.size_approximate);
        assert_eq!(exact_summary.size_bytes, 10);
        let exact_json = serde_json::to_string(&exact_summary).unwrap();
        assert!(
            !exact_json.contains("size_approximate"),
            "exact size must omit size_approximate: {exact_json}"
        );
    }
}
