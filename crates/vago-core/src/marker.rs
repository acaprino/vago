//! Portable copy marker (`vago-portable.json`, schema `vago.portable/1`), per-user portables
//! registry (`portables.json`), and Mukade sandbox recognition.

use crate::catalog;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

/// Schema identifier of a Vago portable copy marker.
pub const PORTABLE_SCHEMA: &str = "vago.portable/1";

/// Marker file name inside a Vago portable folder.
pub const MARKER_FILE: &str = "vago-portable.json";

/// Schema identifier of the per-user portables registry file.
pub const PORTABLES_REGISTRY_SCHEMA: &str = "vago.portables/1";

/// Keys known to this version of Vago when validating `requires` in `vago-portable.json`.
const KNOWN_REQUIREMENTS: &[&str] = &["env", "unset", "guards", "relocate"];

/// Errors returned while reading or validating a portable marker or registry file.
#[derive(Debug)]
pub enum MarkerError {
    Io(std::io::Error),
    Json(serde_json::Error),
    UnsupportedSchema(String),
    UnsupportedRequirement(String),
    InvalidField(String),
}

impl fmt::Display for MarkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => err.fmt(f),
            Self::Json(err) => err.fmt(f),
            Self::UnsupportedSchema(schema) => {
                write!(f, "unsupported portable marker schema: {schema}")
            }
            Self::UnsupportedRequirement(key) => {
                write!(f, "portable marker requires unsupported capability: {key}")
            }
            Self::InvalidField(msg) => f.write_str(msg),
        }
    }
}

impl Error for MarkerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Json(err) => Some(err),
            Self::UnsupportedSchema(_)
            | Self::UnsupportedRequirement(_)
            | Self::InvalidField(_) => None,
        }
    }
}

/// Parsed `vago-portable.json` marker (`vago.portable/1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableMarker {
    pub schema: String,
    #[serde(default)]
    pub requires: Vec<String>,
    pub harness: String,
    pub name: String,
    #[serde(default)]
    pub made_by: Option<String>,
    #[serde(default)]
    pub last_location: Option<String>,
    pub home: String,
    pub program: PortableProgram,
    #[serde(default)]
    pub env: BTreeMap<String, EnvSpec>,
    #[serde(default)]
    pub unset: Vec<UnsetSpec>,
    #[serde(default)]
    pub guards: Vec<GuardSpec>,
    #[serde(default)]
    pub login: Vec<String>,
    #[serde(default)]
    pub services: Vec<ServiceSpec>,
}

/// Program metadata inside `vago-portable.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableProgram {
    pub source: String,
    #[serde(default)]
    pub package: Option<String>,
    pub current: String,
    #[serde(default)]
    pub previous: Option<String>,
    #[serde(default)]
    pub versions: BTreeMap<String, VersionEntry>,
    #[serde(default)]
    pub runtime: Option<serde_json::Value>,
}

/// One installed version inside a portable folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionEntry {
    pub argv: Vec<String>,
}

/// Typed environment value inside `vago-portable.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EnvSpec {
    Path { path: String },
    Home { home: String },
    Value { value: String },
}

impl EnvSpec {
    /// Resolve this typed environment entry against the portable `folder` and `home_dir`.
    #[must_use]
    pub fn resolve(&self, folder: &Path, home_dir: &Path) -> String {
        match self {
            Self::Path { path } => join_portable_rel(folder, path)
                .to_string_lossy()
                .into_owned(),
            Self::Home { home } => join_portable_rel(home_dir, home)
                .to_string_lossy()
                .into_owned(),
            Self::Value { value } => value.clone(),
        }
    }

    /// Resolve this typed environment entry while enforcing that any relative path stays strictly
    /// inside `root` (rejecting absolute paths, drive prefixes, `..` traversal, and escaping symlinks).
    pub fn try_resolve(
        &self,
        root: &Path,
        folder: &Path,
        home_dir: &Path,
        platform: &str,
    ) -> Result<String, MarkerError> {
        match self {
            Self::Path { path } => resolve_contained_rel(root, folder, path, "env.path", platform)
                .map(|p| p.to_string_lossy().into_owned()),
            Self::Home { home } => {
                resolve_contained_rel(root, home_dir, home, "env.home", platform)
                    .map(|p| p.to_string_lossy().into_owned())
            }
            Self::Value { value } => Ok(value.clone()),
        }
    }
}

/// Variable-clearing entry in `vago-portable.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum UnsetSpec {
    Name(String),
    Conditional {
        name: String,
        if_value_matches: String,
    },
}

/// Guard entry refusing self-updates from inside a portable copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuardSpec {
    pub command: Vec<String>,
    #[serde(default)]
    pub unless: Vec<String>,
    #[serde(default)]
    pub always: Vec<String>,
    #[serde(default)]
    pub say: Option<String>,
}

/// Background service metadata inside `vago-portable.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceSpec {
    pub name: String,
    #[serde(default)]
    pub stop: Option<Vec<String>>,
}

/// Resolved portable copy on disk (either a Vago portable or a Mukade sandbox).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortableCopy {
    /// `"vago_portable"` or `"mukade_sandbox"`.
    pub origin: &'static str,
    pub harness: String,
    pub name: String,
    pub folder: PathBuf,
    pub launcher: PathBuf,
    pub home: PathBuf,
    pub config: Option<PathBuf>,
    pub version: Option<String>,
    pub previous_version: Option<String>,
    pub versions_kept: Vec<String>,
    pub moved: bool,
    pub old_location: Option<String>,
    pub env: BTreeMap<String, String>,
    pub login_paths: Vec<PathBuf>,
    pub services: Vec<ServiceSpec>,
}

/// One persisted entry in `%LOCALAPPDATA%\Vago\portables.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredPortable {
    pub folder: String,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub harness: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

/// Per-user registry of known portable folders (`portables.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortablesRegistry {
    pub schema: String,
    #[serde(default)]
    pub portables: Vec<RegisteredPortable>,
}

impl Default for PortablesRegistry {
    fn default() -> Self {
        Self {
            schema: PORTABLES_REGISTRY_SCHEMA.to_string(),
            portables: Vec::new(),
        }
    }
}

/// Parse and validate a `vago-portable.json` document.
///
/// Rejects unknown schema strings and any entry in `requires` not understood by this version of
/// Vago; unknown top-level keys are ignored for forward compatibility.
pub fn parse_marker(json: &str) -> Result<PortableMarker, MarkerError> {
    let marker: PortableMarker = serde_json::from_str(json).map_err(MarkerError::Json)?;
    if marker.schema != PORTABLE_SCHEMA {
        return Err(MarkerError::UnsupportedSchema(marker.schema));
    }
    for req in &marker.requires {
        if !KNOWN_REQUIREMENTS.contains(&req.as_str()) {
            return Err(MarkerError::UnsupportedRequirement(req.clone()));
        }
    }
    if marker.harness.trim().is_empty() {
        return Err(MarkerError::InvalidField(
            "portable marker field \"harness\" is empty".to_string(),
        ));
    }
    if marker.home.trim().is_empty() {
        return Err(MarkerError::InvalidField(
            "portable marker field \"home\" is empty".to_string(),
        ));
    }
    validate_relative_spec(&marker.home, "home")?;
    for rel in &marker.login {
        validate_relative_spec(rel, "login")?;
    }
    for (key, spec) in &marker.env {
        match spec {
            EnvSpec::Path { path } => validate_relative_spec(path, &format!("env.{key}"))?,
            EnvSpec::Home { home } => validate_relative_spec(home, &format!("env.{key}"))?,
            EnvSpec::Value { .. } => {}
        }
    }
    Ok(marker)
}

/// Read and resolve a Vago portable folder containing `vago-portable.json`.
pub fn read_portable(folder: &Path, platform: &str) -> Result<PortableCopy, MarkerError> {
    let marker_path = folder.join(MARKER_FILE);
    let raw = std::fs::read_to_string(&marker_path).map_err(MarkerError::Io)?;
    let marker = parse_marker(&raw)?;

    let canonical_folder = canonicalize_clean(folder);
    let home_dir = resolve_contained_rel(
        &canonical_folder,
        &canonical_folder,
        &marker.home,
        "home",
        platform,
    )?;
    let mut env = BTreeMap::new();
    for (key, spec) in &marker.env {
        env.insert(
            key.clone(),
            spec.try_resolve(&canonical_folder, &canonical_folder, &home_dir, platform)?,
        );
    }

    let command = catalog::entry(&marker.harness)
        .map_or(marker.harness.as_str(), |entry| entry.binary.name.as_str());
    let launcher_name = if platform == "windows" {
        format!("{command}.exe")
    } else {
        command.to_string()
    };
    let launcher = canonical_folder.join(launcher_name);

    let config = resolve_portable_config(&marker.harness, &home_dir, &env);
    let versions_kept: Vec<String> = marker.program.versions.keys().cloned().collect();
    let mut login_paths = Vec::with_capacity(marker.login.len());
    for rel in &marker.login {
        login_paths.push(resolve_contained_rel(
            &canonical_folder,
            &canonical_folder,
            rel,
            "login",
            platform,
        )?);
    }

    let (moved, old_location) = match marker.last_location.as_deref() {
        Some(recorded) if !recorded.is_empty() => {
            let recorded_clean = canonicalize_clean(Path::new(recorded));
            let same = paths_equal_for_platform(&canonical_folder, &recorded_clean, platform);
            (!same, (!same).then(|| recorded.to_string()))
        }
        _ => (false, None),
    };

    Ok(PortableCopy {
        origin: "vago_portable",
        harness: marker.harness,
        name: marker.name,
        folder: canonical_folder,
        launcher,
        home: home_dir,
        config,
        version: (!marker.program.current.is_empty()).then_some(marker.program.current),
        previous_version: marker.program.previous,
        versions_kept,
        moved,
        old_location,
        env,
        login_paths,
        services: marker.services,
    })
}

/// Try to recognise a Mukade sandbox folder either from `sandboxes.json` metadata or by its
/// on-disk layout (`app/node_modules/<pkg>`, `home/`, and a launcher naming Mukade or the home).
#[must_use]
pub fn read_mukade_sandbox(folder: &Path, platform: &str) -> Option<PortableCopy> {
    if folder.join(MARKER_FILE).is_file() {
        return None;
    }
    let home_root = folder.join("home");
    let app_modules = folder.join("app").join("node_modules");
    if !home_root.is_dir() || !app_modules.is_dir() {
        return None;
    }

    for entry in &catalog::catalog().harnesses {
        let Some(pkg_name) = entry.npm_package.as_deref() else {
            continue;
        };
        let pkg_dir = app_modules.join(pkg_name.replace('/', std::path::MAIN_SEPARATOR_STR));
        let pkg_json = pkg_dir.join("package.json");
        if !pkg_json.is_file() {
            continue;
        }
        let launcher_candidates = [
            folder.join(format!("{}.cmd", entry.binary.name)),
            folder.join(&entry.binary.name),
            folder.join(format!("{}.exe", entry.binary.name)),
        ];
        let Some(launcher) = launcher_candidates.into_iter().find(|path| path.is_file()) else {
            continue;
        };
        let launcher_text = std::fs::read_to_string(&launcher).unwrap_or_default();
        let lower = launcher_text.to_ascii_lowercase();
        let looks_like_mukade = lower.contains("mukade")
            || entry
                .home
                .env
                .as_deref()
                .is_some_and(|var| launcher_text.contains(var))
            || (entry.id == "opencode" && launcher_text.contains("XDG_DATA_HOME"));
        if !looks_like_mukade {
            continue;
        }

        let canonical_folder = canonicalize_clean(folder);
        let canonical_launcher = canonical_folder.join(launcher.file_name()?);
        let (home, config) = mukade_sandbox_home_and_config(&entry.id, &canonical_folder);
        let version = std::fs::read_to_string(&pkg_json)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|val| val.get("version")?.as_str().map(str::to_owned));
        let name = canonical_folder
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&entry.id)
            .to_string();

        let _ = platform;
        return Some(PortableCopy {
            origin: "mukade_sandbox",
            harness: entry.id.clone(),
            name,
            folder: canonical_folder,
            launcher: canonical_launcher,
            home,
            config,
            version,
            previous_version: None,
            versions_kept: Vec::new(),
            moved: false,
            old_location: None,
            env: BTreeMap::new(),
            login_paths: Vec::new(),
            services: Vec::new(),
        });
    }
    None
}

/// Read `<mukade-data>/sandboxes.json` if present inside `dir`, returning each sandbox folder
/// listed there.
#[must_use]
pub fn read_mukade_sandboxes_json(dir: &Path) -> Vec<PathBuf> {
    let path = dir.join("sandboxes.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let entries = value
        .as_array()
        .or_else(|| value.get("sandboxes").and_then(|s| s.as_array()));
    let Some(entries) = entries else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|item| {
            let root = item
                .get("root")
                .or_else(|| item.get("folder"))
                .or_else(|| item.get("path"))
                .and_then(|v| v.as_str())?;
            let path = PathBuf::from(root);
            if path.is_absolute() {
                Some(path)
            } else {
                Some(dir.join(path))
            }
        })
        .collect()
}

/// Result of scanning folders for portable copies, retaining non-fatal marker warnings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanOutcome {
    pub found: Vec<PortableCopy>,
    pub warnings: Vec<String>,
}

struct ScanState {
    seen: HashSet<String>,
    warned: HashSet<String>,
    found: Vec<PortableCopy>,
    warnings: Vec<String>,
}

impl ScanState {
    fn new() -> Self {
        Self {
            seen: HashSet::new(),
            warned: HashSet::new(),
            found: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn inspect_dir(&mut self, dir: &Path, platform: &str) -> bool {
        match inspect_any_portable(dir, platform) {
            Some(Ok(copy)) => {
                if self.seen.insert(normalized_key(&copy.folder, platform)) {
                    self.found.push(copy);
                }
                true
            }
            Some(Err(err)) => {
                let clean = canonicalize_clean(dir);
                if self.warned.insert(normalized_key(&clean, platform)) {
                    self.warnings
                        .push(format!("{}: {err}", clean.join(MARKER_FILE).display()));
                }
                true
            }
            None => false,
        }
    }
}

/// Scan `roots` (bounded depth, without following symlink loops) for Vago portable folders
/// (`vago-portable.json`) and Mukade sandboxes (`sandboxes.json` or layout), also collecting
/// warnings for corrupt or unsupported `vago-portable.json` markers.
#[must_use]
pub fn scan_folders_with_warnings(roots: &[PathBuf], platform: &str) -> ScanOutcome {
    const MAX_DEPTH: usize = 6;
    let mut state = ScanState::new();

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        // Check `sandboxes.json` inside a Mukade data folder first.
        for listed in read_mukade_sandboxes_json(root) {
            state.inspect_dir(&listed, platform);
        }
        walk_scan(root, 0, MAX_DEPTH, platform, &mut state);
    }
    ScanOutcome {
        found: state.found,
        warnings: state.warnings,
    }
}

/// Scan `roots` (bounded depth, without following symlink loops) for Vago portable folders
/// (`vago-portable.json`) and Mukade sandboxes (`sandboxes.json` or layout).
#[must_use]
pub fn scan_folders(roots: &[PathBuf], platform: &str) -> Vec<PortableCopy> {
    scan_folders_with_warnings(roots, platform).found
}

fn walk_scan(dir: &Path, depth: usize, max_depth: usize, platform: &str, state: &mut ScanState) {
    if state.inspect_dir(dir, platform) {
        // Never descend inside a portable copy's versions/home/node_modules trees.
        return;
    }
    if depth >= max_depth {
        return;
    }
    // Check nested `sandboxes.json` in subdirectories too.
    if depth > 0 {
        for listed in read_mukade_sandboxes_json(dir) {
            state.inspect_dir(&listed, platform);
        }
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut subdirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file_type = entry.file_type().ok()?;
            if !file_type.is_dir() || file_type.is_symlink() {
                return None;
            }
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if matches!(
                name_str.as_ref(),
                "node_modules" | ".git" | "target" | "versions" | "cache" | "tmp"
            ) {
                return None;
            }
            Some(entry.path())
        })
        .collect();
    subdirs.sort();
    for subdir in subdirs {
        walk_scan(&subdir, depth + 1, max_depth, platform, state);
    }
}

/// Inspect `dir` as either a Vago portable copy (`vago-portable.json`, preserving marker errors)
/// or a Mukade sandbox. Returns `None` if neither is present.
#[must_use]
pub fn inspect_any_portable(
    dir: &Path,
    platform: &str,
) -> Option<Result<PortableCopy, MarkerError>> {
    if dir.join(MARKER_FILE).is_file() {
        Some(read_portable(dir, platform))
    } else {
        read_mukade_sandbox(dir, platform).map(Ok)
    }
}

/// Try reading `dir` as either a Vago portable copy (`vago-portable.json`) or a Mukade sandbox.
#[must_use]
pub fn read_any_portable(dir: &Path, platform: &str) -> Option<PortableCopy> {
    inspect_any_portable(dir, platform).and_then(Result::ok)
}

/// Per-user path of `portables.json`, honouring `VAGO_PORTABLES_FILE` if set.
#[must_use]
pub fn default_portables_path(platform: &str, vars: &catalog::Vars) -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("VAGO_PORTABLES_FILE").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(explicit));
    }
    default_portables_path_without_env(platform, vars)
}

/// Deterministic per-user path of `portables.json` reading no process environment.
#[must_use]
pub fn default_portables_path_without_env(platform: &str, vars: &catalog::Vars) -> Option<PathBuf> {
    match platform {
        "windows" => Some(
            vars.local_app_data
                .as_deref()?
                .join("Vago")
                .join("portables.json"),
        ),
        "macos" => Some(
            vars.home
                .as_deref()?
                .join("Library")
                .join("Application Support")
                .join("Vago")
                .join("portables.json"),
        ),
        _ => {
            let base = match vars.xdg_data_home.as_deref() {
                Some(dir) => dir.to_path_buf(),
                None => vars.home.as_deref()?.join(".local").join("share"),
            };
            Some(base.join("vago").join("portables.json"))
        }
    }
}

/// Read `portables.json` from `path`; returns an empty registry if the file does not exist yet.
pub fn load_registry(path: &Path) -> Result<PortablesRegistry, MarkerError> {
    match std::fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str(&raw).map_err(MarkerError::Json),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(PortablesRegistry::default()),
        Err(err) => Err(MarkerError::Io(err)),
    }
}

/// Atomically write `portables.json` through a temporary file in the same directory and rename.
pub fn save_registry(path: &Path, registry: &PortablesRegistry) -> Result<(), MarkerError> {
    let parent = path.parent().ok_or_else(|| {
        MarkerError::InvalidField(format!(
            "portables registry path has no parent directory: {}",
            path.display()
        ))
    })?;
    std::fs::create_dir_all(parent).map_err(MarkerError::Io)?;
    let mut json = serde_json::to_string_pretty(registry).map_err(MarkerError::Json)?;
    json.push('\n');

    let tmp_name = format!(
        ".portables-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let tmp_path = parent.join(tmp_name);
    std::fs::write(&tmp_path, json).map_err(MarkerError::Io)?;
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(MarkerError::Io(err));
    }
    Ok(())
}

/// Merge discovered `copies` into `registry`, deduplicating by canonical path. Returns the number
/// of newly added entries.
pub fn merge_into_registry(
    registry: &mut PortablesRegistry,
    copies: &[PortableCopy],
    platform: &str,
) -> usize {
    let mut existing: HashSet<String> = registry
        .portables
        .iter()
        .map(|entry| normalized_key(&canonicalize_clean(Path::new(&entry.folder)), platform))
        .collect();
    let mut added = 0usize;
    for copy in copies {
        let key = normalized_key(&copy.folder, platform);
        if existing.insert(key) {
            registry.portables.push(RegisteredPortable {
                folder: copy.folder.to_string_lossy().into_owned(),
                origin: Some(copy.origin.to_string()),
                harness: Some(copy.harness.clone()),
                name: Some(copy.name.clone()),
            });
            added += 1;
        }
    }
    added
}

/// Canonicalize `path` (or its longest existing ancestor + remaining components), stripping the
/// Windows `\\?\` verbatim prefix for clean comparisons and user-facing display.
#[must_use]
pub fn canonicalize_clean(path: &Path) -> PathBuf {
    let resolved = if let Ok(canonical) = std::fs::canonicalize(path) {
        canonical
    } else {
        let mut suffix = Vec::new();
        let mut cursor = path;
        let base = loop {
            if let Ok(canonical) = std::fs::canonicalize(cursor) {
                break Some(canonical);
            }
            let Some(name) = cursor.file_name() else {
                break None;
            };
            suffix.push(name.to_os_string());
            let Some(parent) = cursor.parent() else {
                break None;
            };
            cursor = parent;
        };
        match base {
            Some(mut canonical) => {
                for segment in suffix.into_iter().rev() {
                    canonical.push(segment);
                }
                canonical
            }
            None => path.to_path_buf(),
        }
    };
    strip_verbatim_prefix(&resolved)
}

fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(local) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(local);
    }
    path.to_path_buf()
}

pub(crate) fn paths_equal_for_platform(a: &Path, b: &Path, platform: &str) -> bool {
    normalized_key(a, platform) == normalized_key(b, platform)
}

pub(crate) fn normalized_key(path: &Path, platform: &str) -> String {
    let text = path.to_string_lossy();
    if platform == "windows" {
        text.replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    } else if text == "/" {
        "/".to_string()
    } else {
        text.trim_end_matches('/').to_string()
    }
}

fn validate_relative_spec(rel: &str, field: &str) -> Result<(), MarkerError> {
    let trimmed = rel.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Ok(());
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(MarkerError::InvalidField(format!(
            "portable marker field \"{field}\" must be relative to the portable folder: {rel:?}"
        )));
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(MarkerError::InvalidField(format!(
            "portable marker field \"{field}\" must not contain a drive prefix: {rel:?}"
        )));
    }
    for segment in trimmed.split(['/', '\\']) {
        if segment == ".." {
            return Err(MarkerError::InvalidField(format!(
                "portable marker field \"{field}\" must not traverse parent directories: {rel:?}"
            )));
        }
    }
    let normalized = trimmed.replace('\\', "/");
    for comp in Path::new(&normalized).components() {
        match comp {
            std::path::Component::CurDir | std::path::Component::Normal(_) => {}
            std::path::Component::Prefix(_)
            | std::path::Component::RootDir
            | std::path::Component::ParentDir => {
                return Err(MarkerError::InvalidField(format!(
                    "portable marker field \"{field}\" escapes the portable folder: {rel:?}"
                )));
            }
        }
    }
    Ok(())
}

fn resolve_contained_rel(
    root: &Path,
    base: &Path,
    rel: &str,
    field: &str,
    platform: &str,
) -> Result<PathBuf, MarkerError> {
    validate_relative_spec(rel, field)?;
    let joined = join_portable_rel(base, rel.trim());
    let resolved = canonicalize_clean(&joined);
    if !is_within_root(&resolved, root, platform) {
        return Err(MarkerError::InvalidField(format!(
            "portable marker field \"{field}\" resolves outside the portable folder: {}",
            resolved.display()
        )));
    }
    Ok(resolved)
}

fn is_within_root(path: &Path, root: &Path, platform: &str) -> bool {
    let p_key = normalized_key(path, platform);
    let r_key = normalized_key(&canonicalize_clean(root), platform);
    if p_key == r_key {
        return true;
    }
    let sep = if platform == "windows" { '\\' } else { '/' };
    p_key.starts_with(&format!("{r_key}{sep}"))
}

fn join_portable_rel(base: &Path, rel: &str) -> PathBuf {
    if rel == "." || rel.is_empty() {
        base.to_path_buf()
    } else {
        let mut out = base.to_path_buf();
        for segment in rel.split(['/', '\\']) {
            if !segment.is_empty() && segment != "." {
                out.push(segment);
            }
        }
        out
    }
}

fn resolve_portable_config(
    harness: &str,
    home_dir: &Path,
    env: &BTreeMap<String, String>,
) -> Option<PathBuf> {
    if harness == "deepseek_harness" {
        return None;
    }
    if harness == "opencode" {
        if let Some(xdg) = env.get("XDG_CONFIG_HOME") {
            return Some(PathBuf::from(xdg).join("opencode"));
        }
        return Some(home_dir.join("config").join("opencode"));
    }
    if harness == "antigravity" {
        return Some(home_dir.join(".gemini").join("config"));
    }
    if let Some(env_name) = catalog::config_env(harness)
        && let Some(val) = env.get(env_name)
    {
        return Some(PathBuf::from(val));
    }
    Some(home_dir.to_path_buf())
}

fn mukade_sandbox_home_and_config(harness: &str, folder: &Path) -> (PathBuf, Option<PathBuf>) {
    match harness {
        "claude_code" => {
            let h = folder.join("home").join(".claude");
            (h.clone(), Some(h))
        }
        "codex" => {
            let h = folder.join("home").join(".codex");
            (h.clone(), Some(h))
        }
        "pi" => {
            let h = folder.join("home").join(".pi").join("agent");
            (h.clone(), Some(h))
        }
        "deepseek_harness" => (folder.join("home").join(".dsh"), None),
        "opencode" => (
            folder.join("home").join("share").join("opencode"),
            Some(folder.join("home").join("config").join("opencode")),
        ),
        _ => {
            let h = folder.join("home");
            (h.clone(), Some(h))
        }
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
                .join(format!("vago-core-marker-{tag}-{}-{n}", std::process::id()));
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
    fn parses_valid_marker_and_rejects_unknown_requires() {
        let dir = TempDir::new("valid");
        let canonical = canonicalize_clean(&dir.0);
        let marker = serde_json::json!({
            "schema": "vago.portable/1",
            "requires": ["env", "unset", "guards"],
            "harness": "claude_code",
            "name": "claude-work",
            "last_location": canonical.to_string_lossy(),
            "home": "home",
            "program": {
                "source": "npm",
                "package": "@anthropic-ai/claude-code",
                "current": "2.1.340",
                "previous": "2.1.332",
                "versions": {
                    "2.1.332": { "argv": ["versions/2.1.332/claude"] },
                    "2.1.340": { "argv": ["versions/2.1.340/claude"] }
                }
            },
            "env": {
                "CLAUDE_CONFIG_DIR": { "home": "." },
                "TEMP": { "path": "tmp" },
                "DISABLE_UPDATES": { "value": "1" }
            },
            "login": ["home/.credentials.json"]
        });
        std::fs::write(dir.0.join(MARKER_FILE), marker.to_string()).unwrap();

        let copy = read_portable(&dir.0, "linux").unwrap();
        assert_eq!(copy.harness, "claude_code");
        assert_eq!(copy.name, "claude-work");
        assert_eq!(copy.version.as_deref(), Some("2.1.340"));
        assert_eq!(copy.previous_version.as_deref(), Some("2.1.332"));
        assert_eq!(copy.versions_kept, vec!["2.1.332", "2.1.340"]);
        assert!(!copy.moved);
        assert_eq!(copy.home, canonical.join("home"));
        assert_eq!(
            copy.config.as_deref(),
            Some(canonical.join("home").as_path())
        );
        assert_eq!(
            copy.env.get("CLAUDE_CONFIG_DIR").map(String::as_str),
            Some(canonical.join("home").to_string_lossy().as_ref())
        );

        let bad_req = r#"{
            "schema": "vago.portable/1",
            "requires": ["env", "future_unknown_feature"],
            "harness": "claude_code",
            "name": "x",
            "home": "home",
            "program": { "source": "npm", "current": "1.0.0" }
        }"#;
        assert!(matches!(
            parse_marker(bad_req),
            Err(MarkerError::UnsupportedRequirement(ref key)) if key == "future_unknown_feature"
        ));
    }

    #[test]
    fn detects_moved_portable_and_mukade_sandbox_layout() {
        let dir = TempDir::new("moved");
        let marker = r#"{
            "schema": "vago.portable/1",
            "requires": ["env"],
            "harness": "claude_code",
            "name": "moved-box",
            "last_location": "/old/location/moved-box",
            "home": "home",
            "program": { "source": "npm", "current": "2.1.332" }
        }"#;
        std::fs::write(dir.0.join(MARKER_FILE), marker).unwrap();
        let copy = read_portable(&dir.0, "linux").unwrap();
        assert!(copy.moved);
        assert_eq!(
            copy.old_location.as_deref(),
            Some("/old/location/moved-box")
        );

        let mukade_data = TempDir::new("mukade-data");
        let sandbox = mukade_data.0.join("sandboxes").join("claude_code-try");
        let pkg = sandbox
            .join("app")
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::create_dir_all(sandbox.join("home").join(".claude")).unwrap();
        std::fs::write(
            pkg.join("package.json"),
            r#"{"name":"@anthropic-ai/claude-code","version":"2.1.311","bin":{"claude":"bin/claude.exe"}}"#,
        )
        .unwrap();
        std::fs::write(
            sandbox.join("claude.cmd"),
            "@echo off\r\nrem installed by mukade\r\nset \"CLAUDE_CONFIG_DIR=%~dp0home\\.claude\"\r\n",
        )
        .unwrap();
        std::fs::write(
            mukade_data.0.join("sandboxes.json"),
            serde_json::json!([{ "harness": "claude_code", "name": "try", "root": sandbox.to_string_lossy() }]).to_string(),
        )
        .unwrap();

        let scanned = scan_folders(std::slice::from_ref(&mukade_data.0), "windows");
        assert_eq!(scanned.len(), 1);
        assert_eq!(scanned[0].origin, "mukade_sandbox");
        assert_eq!(scanned[0].harness, "claude_code");
        assert_eq!(scanned[0].version.as_deref(), Some("2.1.311"));
        assert!(scanned[0].home.ends_with(".claude"));
    }

    #[test]
    fn registry_saves_atomically_and_deduplicates() {
        let dir = TempDir::new("reg");
        let reg_path = dir.0.join("Vago").join("portables.json");
        let mut reg = load_registry(&reg_path).unwrap();
        assert!(reg.portables.is_empty());

        let box_dir = dir.0.join("my-claude");
        std::fs::create_dir_all(&box_dir).unwrap();
        let copy = PortableCopy {
            origin: "vago_portable",
            harness: "claude_code".to_string(),
            name: "my-claude".to_string(),
            folder: canonicalize_clean(&box_dir),
            launcher: canonicalize_clean(&box_dir).join("claude"),
            home: canonicalize_clean(&box_dir).join("home"),
            config: Some(canonicalize_clean(&box_dir).join("home")),
            version: Some("2.1.332".to_string()),
            previous_version: None,
            versions_kept: vec!["2.1.332".to_string()],
            moved: false,
            old_location: None,
            env: BTreeMap::new(),
            login_paths: Vec::new(),
            services: Vec::new(),
        };

        assert_eq!(
            merge_into_registry(&mut reg, std::slice::from_ref(&copy), "linux"),
            1
        );
        assert_eq!(merge_into_registry(&mut reg, &[copy], "linux"), 0);
        save_registry(&reg_path, &reg).unwrap();

        let loaded = load_registry(&reg_path).unwrap();
        assert_eq!(loaded.portables.len(), 1);
        assert_eq!(loaded.portables[0].name.as_deref(), Some("my-claude"));
    }

    #[test]
    fn rejects_traversal_and_absolute_paths_in_portable_marker() {
        for bad_home in [
            "../victim",
            "/etc/claude",
            r"C:\Users\victim\.claude",
            r"..\escape",
        ] {
            let doc = serde_json::json!({
                "schema": "vago.portable/1",
                "requires": ["env"],
                "harness": "claude_code",
                "name": "bad",
                "home": bad_home,
                "program": { "source": "npm", "current": "1.0.0" }
            })
            .to_string();
            assert!(
                matches!(parse_marker(&doc), Err(MarkerError::InvalidField(_))),
                "expected InvalidField for home={bad_home}"
            );
        }

        let bad_login = r#"{
            "schema": "vago.portable/1",
            "requires": ["env"],
            "harness": "claude_code",
            "name": "bad",
            "home": "home",
            "program": { "source": "npm", "current": "1.0.0" },
            "login": ["../../.ssh/id_rsa"]
        }"#;
        assert!(matches!(
            parse_marker(bad_login),
            Err(MarkerError::InvalidField(_))
        ));

        let bad_env = r#"{
            "schema": "vago.portable/1",
            "requires": ["env"],
            "harness": "claude_code",
            "name": "bad",
            "home": "home",
            "program": { "source": "npm", "current": "1.0.0" },
            "env": { "CLAUDE_CONFIG_DIR": { "path": "/etc" } }
        }"#;
        assert!(matches!(
            parse_marker(bad_env),
            Err(MarkerError::InvalidField(_))
        ));
    }

    #[test]
    fn scan_reports_incompatible_and_corrupt_markers_as_warnings() {
        let root = TempDir::new("scan-warn");
        let future_box = root.0.join("future-portable");
        std::fs::create_dir_all(&future_box).unwrap();
        std::fs::write(
            future_box.join(MARKER_FILE),
            r#"{
                "schema": "vago.portable/1",
                "requires": ["env", "future_isolation_v9"],
                "harness": "claude_code",
                "name": "future",
                "home": "home",
                "program": { "source": "npm", "current": "3.0.0" }
            }"#,
        )
        .unwrap();

        let corrupt_box = root.0.join("corrupt-portable");
        std::fs::create_dir_all(&corrupt_box).unwrap();
        std::fs::write(corrupt_box.join(MARKER_FILE), "{ not valid json").unwrap();

        let outcome = scan_folders_with_warnings(std::slice::from_ref(&root.0), "linux");
        assert!(outcome.found.is_empty());
        assert_eq!(outcome.warnings.len(), 2);
        assert!(
            outcome
                .warnings
                .iter()
                .any(|w| w.contains("future_isolation_v9"))
        );
        assert!(
            outcome
                .warnings
                .iter()
                .any(|w| w.contains("corrupt-portable"))
        );
    }
}
