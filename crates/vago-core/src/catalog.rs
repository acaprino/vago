//! The program catalog: one versioned JSON file compiled into `vago-core` (`include_str!`)
//! naming, per harness and per platform, the command name, well-known binary locations,
//! beside-store launchers, home and configuration folders, npm package name, and verified
//! update-disabling environment switches.
//!
//! Harnesses are keyed by string ids, and unknown ids parse cleanly so newer catalogs do not
//! break older consumers. Platform selection is a compile-time fact (`"windows"`, `"macos"`,
//! `"linux"`), and any location referencing an unset token (such as `{app_data}` on Unix) is
//! skipped rather than guessed.

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Schema identifier of the embedded harness catalog.
pub const SCHEMA: &str = "vago.harness-catalog/1";

/// Canonical string ids of the seven harnesses managed by Vago, in catalog order.
pub const HARNESS_IDS: &[&str] = &[
    "claude_code",
    "codex",
    "opencode",
    "pi",
    "hermes",
    "deepseek_harness",
    "antigravity",
];

/// The embedded catalog JSON as shipped with `vago-core`.
const CATALOG_JSON: &str = include_str!("../catalog/harnesses.json");

/// Errors returned when parsing or validating a harness catalog JSON document.
#[derive(Debug)]
pub enum CatalogError {
    /// JSON deserialization failed.
    Json(serde_json::Error),
    /// A catalog entry declared an empty `id`.
    EmptyId,
    /// Two catalog entries declared the same `id`.
    DuplicateId(String),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => err.fmt(f),
            Self::EmptyId => f.write_str("harness catalog entry has an empty id"),
            Self::DuplicateId(id) => write!(f, "duplicate harness catalog id: {id}"),
        }
    }
}

impl Error for CatalogError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Json(err) => Some(err),
            Self::EmptyId | Self::DuplicateId(_) => None,
        }
    }
}

/// Parsed program catalog.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Catalog {
    /// Catalog schema string (`vago.harness-catalog/1`).
    pub schema: String,
    /// Harness entries in canonical catalog order.
    pub harnesses: Vec<Entry>,
}

/// One harness's program-side catalog entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Entry {
    /// Stable string identifier (e.g. `"claude_code"`). Unknown ids parse without error.
    pub id: String,
    /// Human-readable display name.
    pub display: String,
    /// Executable command name and well-known locations.
    pub binary: Binary,
    /// Home folder variable and default path.
    pub home: Home,
    /// Configuration folder (plugins, settings, MCP servers). `None` when unestablished
    /// for a catalog entry.
    #[serde(default)]
    pub config: Option<Config>,
    /// Official npm package name when the harness distributes via npm.
    #[serde(default)]
    pub npm_package: Option<String>,
    /// Verified switches that disable automatic update checks or self-updates.
    #[serde(default)]
    pub update_switches: UpdateSwitches,
}

/// Command name and known executable paths for a harness.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Binary {
    /// Bare command name installed on `PATH` (e.g. `"claude"`, `"dsh"`).
    pub name: String,
    /// Well-known install locations per OS.
    pub locations: Locations,
    /// Relative executable paths a self-contained copy may keep beside its store.
    #[serde(default)]
    pub beside_store: Locations,
}

/// Per-platform lists of candidate paths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Locations {
    /// Windows candidate paths.
    #[serde(default)]
    pub windows: Vec<String>,
    /// macOS candidate paths.
    #[serde(default)]
    pub macos: Vec<String>,
    /// Linux candidate paths.
    #[serde(default)]
    pub linux: Vec<String>,
}

impl Locations {
    /// Candidate list for `platform` (`"windows"`, `"macos"`, or `"linux"`).
    /// Returns an empty slice for unrecognized platform keys.
    #[must_use]
    pub fn on(&self, platform: &str) -> &[String] {
        match platform {
            "windows" => &self.windows,
            "macos" => &self.macos,
            "linux" => &self.linux,
            _ => &[],
        }
    }
}

/// A harness's home folder convention and the environment variables that move it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Home {
    /// Primary environment variable that moves the home folder, if the harness has one.
    #[serde(default)]
    pub env: Option<String>,
    /// Default home path template.
    pub default: String,
    /// Platform-specific overrides of [`Home::default`].
    #[serde(default)]
    pub default_on: PlatformDefault,
    /// Additional environment variables that move parts of the home (e.g. OpenCode's `XDG_*`).
    #[serde(default)]
    pub extra_envs: Vec<String>,
}

/// A harness's configuration folder convention.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Config {
    /// Environment variable that moves the configuration folder; `None` when only path tokens do.
    #[serde(default)]
    pub env: Option<String>,
    /// Default configuration folder template.
    pub default: String,
    /// Platform-specific overrides of [`Config::default`].
    #[serde(default)]
    pub default_on: PlatformDefault,
}

/// Optional per-platform override for a default path template.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct PlatformDefault {
    /// Override on Windows.
    #[serde(default)]
    pub windows: Option<String>,
    /// Override on macOS.
    #[serde(default)]
    pub macos: Option<String>,
    /// Override on Linux.
    #[serde(default)]
    pub linux: Option<String>,
}

impl PlatformDefault {
    /// Return the platform-specific override when set (`"windows"`, `"macos"`, or `"linux"`),
    /// otherwise `fallback`.
    #[must_use]
    pub fn on<'a>(&'a self, platform: &str, fallback: &'a str) -> &'a str {
        let own = match platform {
            "windows" => self.windows.as_deref(),
            "macos" => self.macos.as_deref(),
            "linux" => self.linux.as_deref(),
            _ => None,
        };
        own.unwrap_or(fallback)
    }
}

/// Verified switches for turning off update checks or self-updates.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct UpdateSwitches {
    /// Environment variable key/value pairs verified to suppress update checks or self-updates.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// Directory variables used to expand catalog path templates.
///
/// Kept as an explicit value so tests and callers can supply deterministic paths without reading
/// or mutating the process environment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vars {
    /// `{home}`: `USERPROFILE` on Windows, `HOME` elsewhere.
    pub home: Option<PathBuf>,
    /// `{app_data}`: `APPDATA` on Windows.
    pub app_data: Option<PathBuf>,
    /// `{local_app_data}`: `LOCALAPPDATA` on Windows.
    pub local_app_data: Option<PathBuf>,
    /// `{xdg_data_home}`: `XDG_DATA_HOME`, falling back to `{home}/.local/share`.
    pub xdg_data_home: Option<PathBuf>,
    /// `{xdg_config_home}`: `XDG_CONFIG_HOME`, falling back to `{home}/.config`.
    pub xdg_config_home: Option<PathBuf>,
}

impl Vars {
    /// Read expansion variables from the current process environment.
    #[must_use]
    pub fn from_env() -> Self {
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .or_else(|| var("HOME"))
            .or_else(|| var("USERPROFILE"));
        Self {
            home,
            app_data: var("APPDATA"),
            local_app_data: var("LOCALAPPDATA"),
            xdg_data_home: var("XDG_DATA_HOME"),
            xdg_config_home: var("XDG_CONFIG_HOME"),
        }
    }
}

/// Compile-time platform key used to index catalog tables (`"windows"`, `"macos"`, or `"linux"`).
#[must_use]
pub const fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// Parse and validate a catalog JSON document.
///
/// Unknown harness ids parse cleanly into [`Entry::id`]; empty or duplicate ids are rejected.
pub fn parse_catalog(json: &str) -> Result<Catalog, CatalogError> {
    let catalog: Catalog = serde_json::from_str(json).map_err(CatalogError::Json)?;
    let mut seen = HashSet::with_capacity(catalog.harnesses.len());
    for entry in &catalog.harnesses {
        if entry.id.is_empty() {
            return Err(CatalogError::EmptyId);
        }
        if !seen.insert(entry.id.as_str()) {
            return Err(CatalogError::DuplicateId(entry.id.clone()));
        }
    }
    Ok(catalog)
}

/// Return the embedded catalog, parsed once at first access.
#[must_use]
pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        parse_catalog(CATALOG_JSON).expect("embedded catalog/harnesses.json must be valid JSON")
    })
}

/// Look up a harness entry by its string id (`None` if not in Vago's catalog).
#[must_use]
pub fn entry(id: &str) -> Option<&'static Entry> {
    catalog().harnesses.iter().find(|entry| entry.id == id)
}

/// Well-known binary locations for `id` on `platform`, expanded with `vars`.
///
/// Locations referencing an unset token are skipped. Returns an empty `Vec` for unknown ids.
#[must_use]
pub fn binary_candidates_with(id: &str, platform: &str, vars: &Vars) -> Vec<PathBuf> {
    let Some(entry) = entry(id) else {
        return Vec::new();
    };
    entry
        .binary
        .locations
        .on(platform)
        .iter()
        .filter_map(|location| expand(location, vars))
        .collect()
}

/// [`binary_candidates_with`] for this machine's platform and process environment.
#[must_use]
pub fn binary_candidates(id: &str) -> Vec<PathBuf> {
    binary_candidates_with(id, platform(), &Vars::from_env())
}

/// Relative executable paths a self-contained copy may keep beside its store on `platform`.
#[must_use]
pub fn engines_beside_store(id: &str, platform: &str) -> &'static [String] {
    entry(id).map_or(&[], |entry| entry.binary.beside_store.on(platform))
}

/// Default home folder for `id` on `platform`, expanded with `vars`.
#[must_use]
pub fn home_default_on(id: &str, platform: &str, vars: &Vars) -> Option<PathBuf> {
    let home = &entry(id)?.home;
    expand(home.default_on.on(platform, &home.default), vars)
}

/// [`home_default_on`] for this machine's platform.
#[must_use]
pub fn home_default_with(id: &str, vars: &Vars) -> Option<PathBuf> {
    home_default_on(id, platform(), vars)
}

/// [`home_default_on`] for this machine's platform and process environment.
#[must_use]
pub fn home_default(id: &str) -> Option<PathBuf> {
    home_default_with(id, &Vars::from_env())
}

/// Primary environment variable that moves a harness's home folder, if any.
#[must_use]
pub fn home_env(id: &str) -> Option<&'static str> {
    entry(id)?.home.env.as_deref()
}

/// Default configuration folder for `id` on `platform`, expanded with `vars`.
///
/// Returns `None` for unknown ids, harnesses without an established config folder
/// (DeepSeek Harness), or when a required token is unset.
#[must_use]
pub fn config_default_on(id: &str, platform: &str, vars: &Vars) -> Option<PathBuf> {
    let config = entry(id)?.config.as_ref()?;
    expand(config.default_on.on(platform, &config.default), vars)
}

/// [`config_default_on`] for this machine's platform.
#[must_use]
pub fn config_default_with(id: &str, vars: &Vars) -> Option<PathBuf> {
    config_default_on(id, platform(), vars)
}

/// Environment variable that moves a harness's configuration folder, when one exists.
#[must_use]
pub fn config_env(id: &str) -> Option<&'static str> {
    entry(id)?.config.as_ref()?.env.as_deref()
}

/// Deterministic variant of [`config_root`] taking an explicit environment override value,
/// platform key, and expansion variables.
#[must_use]
pub fn config_root_with(
    id: &str,
    env_value: Option<&OsStr>,
    platform: &str,
    vars: &Vars,
) -> Option<(PathBuf, &'static str)> {
    if config_env(id).is_some()
        && let Some(value) = env_value.filter(|value| !value.is_empty())
    {
        return Some((PathBuf::from(value), "environment"));
    }
    config_default_on(id, platform, vars).map(|path| (path, "default"))
}

/// Resolve a harness's configuration folder on this machine and report its source:
/// `"environment"` when [`config_env`] is set to a non-empty value, else `"default"`.
#[must_use]
pub fn config_root(id: &str) -> Option<(PathBuf, &'static str)> {
    let env_value = config_env(id).and_then(std::env::var_os);
    config_root_with(id, env_value.as_deref(), platform(), &Vars::from_env())
}

/// Official npm package name for `id`, if distributed through npm.
#[must_use]
pub fn npm_package(id: &str) -> Option<&'static str> {
    entry(id)?.npm_package.as_deref()
}

/// Verified update-disabling switches for `id`.
#[must_use]
pub fn update_switches(id: &str) -> Option<&'static UpdateSwitches> {
    Some(&entry(id)?.update_switches)
}

/// Expand `{home}` and data-directory tokens in a catalog path template.
///
/// A missing or unknown token yields `None` instead of leaving literal `{token}` text in the
/// path. Only the template text is tokenized, so directory names inside `vars` that happen to
/// contain `{...}` (or non-UTF-8 OS bytes) are preserved verbatim.
#[must_use]
pub fn expand(location: &str, vars: &Vars) -> Option<PathBuf> {
    let mut path = OsString::new();
    let mut rest = location;
    while let Some((literal, after_open)) = rest.split_once('{') {
        path.push(literal.replace('/', std::path::MAIN_SEPARATOR_STR));
        let (token, after_close) = after_open.split_once('}')?;
        match token {
            "home" => path.push(vars.home.as_deref()?),
            "app_data" => path.push(vars.app_data.as_deref()?),
            "local_app_data" => path.push(vars.local_app_data.as_deref()?),
            "xdg_data_home" => match vars.xdg_data_home.as_deref() {
                Some(dir) => path.push(dir),
                None => path.push(vars.home.as_deref()?.join(".local").join("share")),
            },
            "xdg_config_home" => match vars.xdg_config_home.as_deref() {
                Some(dir) => path.push(dir),
                None => path.push(vars.home.as_deref()?.join(".config")),
            },
            _ => return None,
        }
        rest = after_close;
    }
    path.push(rest.replace('/', std::path::MAIN_SEPARATOR_STR));
    Some(path.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vars {
        Vars {
            home: Some(PathBuf::from("/home/user")),
            app_data: Some(PathBuf::from("/app-data")),
            local_app_data: Some(PathBuf::from("/local-app-data")),
            xdg_data_home: None,
            xdg_config_home: None,
        }
    }

    #[test]
    fn embedded_catalog_covers_all_seven_harnesses_once() {
        let cat = catalog();
        assert_eq!(cat.schema, SCHEMA);
        let ids: Vec<&str> = cat.harnesses.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, HARNESS_IDS);
        for id in HARNESS_IDS {
            let item = entry(id).expect("known harness id must resolve");
            assert_eq!(item.id, *id);
            assert!(!item.display.is_empty());
            assert!(!item.binary.name.is_empty());
            assert!(!item.home.default.is_empty());
        }
        assert!(entry("antigravity_ide").is_none());
        assert!(entry("vscode_copilot").is_none());
        assert!(entry("future_harness").is_none());
    }

    #[test]
    fn unknown_harness_id_parses_cleanly() {
        let json = r#"{
            "schema": "vago.harness-catalog/1",
            "harnesses": [{
                "id": "future_agent",
                "display": "Future Agent",
                "binary": { "name": "future", "locations": {} },
                "home": { "default": "{home}/.future" }
            }]
        }"#;
        let parsed = parse_catalog(json).expect("unknown harness id should parse");
        assert_eq!(parsed.harnesses.len(), 1);
        assert_eq!(parsed.harnesses[0].id, "future_agent");
        assert!(parsed.harnesses[0].config.is_none());
        assert!(parsed.harnesses[0].npm_package.is_none());
        assert!(parsed.harnesses[0].update_switches.env.is_empty());
    }

    #[test]
    fn binary_locations_and_beside_store_match_platform_expectations() {
        let v = vars();
        assert_eq!(
            binary_candidates_with("claude_code", "windows", &v),
            vec![
                PathBuf::from("/home/user/.local/bin/claude.exe"),
                PathBuf::from("/home/user/.local/bin/claude"),
            ]
        );
        assert_eq!(
            binary_candidates_with("claude_code", "linux", &v),
            vec![PathBuf::from("/home/user/.local/bin/claude")]
        );
        assert_eq!(
            binary_candidates_with("codex", "windows", &v),
            vec![PathBuf::from(
                "/local-app-data/Programs/OpenAI/Codex/bin/codex.exe"
            )]
        );
        assert_eq!(
            binary_candidates_with("antigravity", "windows", &v),
            vec![
                PathBuf::from("/local-app-data/agy/bin/agy.exe"),
                PathBuf::from("/local-app-data/Microsoft/WinGet/Links/agy.exe"),
            ]
        );
        assert_eq!(
            binary_candidates_with("pi", "windows", &v),
            vec![
                PathBuf::from("/home/user/.pi/agent/bin/pi.cmd"),
                PathBuf::from("/app-data/npm/pi.cmd"),
            ]
        );
        assert!(binary_candidates_with("unknown", "linux", &v).is_empty());
        assert!(
            engines_beside_store("claude_code", "windows")
                .iter()
                .any(|p| p == "claude.exe")
        );
        assert!(engines_beside_store("antigravity", "linux").is_empty());
        assert!(engines_beside_store("unknown", "linux").is_empty());
    }

    #[test]
    fn missing_or_unknown_token_skips_location_instead_of_emitting_literal() {
        let unix = Vars {
            home: Some(PathBuf::from("/home/user")),
            ..Vars::default()
        };
        assert!(binary_candidates_with("codex", "windows", &unix).is_empty());
        assert!(expand("{nonesuch}/x", &unix).is_none());
        assert!(expand("{unclosed/x", &unix).is_none());
    }

    #[test]
    fn expand_preserves_token_like_text_inside_directory_values() {
        let home = PathBuf::from("/profiles/{app_data}");
        let v = Vars {
            home: Some(home.clone()),
            ..vars()
        };
        assert_eq!(
            home_default_on("pi", "linux", &v),
            Some(home.join(".pi").join("agent"))
        );
    }

    #[test]
    fn homes_and_configs_match_per_platform_defaults_and_env_vars() {
        let v = vars();
        assert_eq!(home_env("claude_code"), Some("CLAUDE_CONFIG_DIR"));
        assert_eq!(
            home_default_on("claude_code", "linux", &v),
            Some(PathBuf::from("/home/user/.claude"))
        );
        assert_eq!(home_env("codex"), Some("CODEX_HOME"));
        assert_eq!(
            home_default_on("codex", "windows", &v),
            Some(PathBuf::from("/home/user/.codex"))
        );
        assert_eq!(home_env("opencode"), None);
        assert_eq!(
            home_default_on("opencode", "linux", &v),
            Some(PathBuf::from("/home/user/.local/share/opencode"))
        );
        assert_eq!(
            config_default_on("opencode", "windows", &v),
            Some(PathBuf::from("/home/user/.config/opencode"))
        );
        let xdg = Vars {
            xdg_data_home: Some(PathBuf::from("/xdg-data")),
            xdg_config_home: Some(PathBuf::from("/xdg-config")),
            ..vars()
        };
        assert_eq!(
            home_default_on("opencode", "linux", &xdg),
            Some(PathBuf::from("/xdg-data/opencode"))
        );
        assert_eq!(
            config_default_on("opencode", "linux", &xdg),
            Some(PathBuf::from("/xdg-config/opencode"))
        );
        assert_eq!(
            entry("opencode").expect("opencode entry").home.extra_envs,
            vec![
                "XDG_DATA_HOME",
                "XDG_CONFIG_HOME",
                "XDG_STATE_HOME",
                "XDG_CACHE_HOME",
            ]
        );
        assert_eq!(home_env("pi"), Some("PI_CODING_AGENT_DIR"));
        assert_eq!(
            home_default_on("pi", "linux", &v),
            Some(PathBuf::from("/home/user/.pi/agent"))
        );
        assert_eq!(home_env("hermes"), Some("HERMES_HOME"));
        assert_eq!(
            home_default_on("hermes", "windows", &v),
            Some(PathBuf::from("/local-app-data/hermes"))
        );
        assert_eq!(
            home_default_on("hermes", "linux", &v),
            Some(PathBuf::from("/home/user/.hermes"))
        );
        assert_eq!(
            config_default_on("hermes", "windows", &v),
            Some(PathBuf::from("/local-app-data/hermes"))
        );
        assert_eq!(home_env("deepseek_harness"), Some("DSH_HOME"));
        assert_eq!(
            home_default_on("deepseek_harness", "windows", &v),
            Some(PathBuf::from("/home/user/.dsh"))
        );
        assert_eq!(
            config_default_on("deepseek_harness", "linux", &v),
            home_default_on("deepseek_harness", "linux", &v)
        );
        assert_eq!(config_env("deepseek_harness"), Some("DSH_HOME"));
        assert_eq!(home_env("antigravity"), None);
        assert_eq!(
            home_default_on("antigravity", "windows", &v),
            Some(PathBuf::from("/home/user/.gemini/antigravity-cli"))
        );
        assert_eq!(
            config_default_on("antigravity", "linux", &v),
            Some(PathBuf::from("/home/user/.gemini/config"))
        );
        assert_eq!(config_env("antigravity"), None);
    }

    #[test]
    fn npm_packages_and_verified_update_switches_match_facts_reference() {
        assert_eq!(
            npm_package("claude_code"),
            Some("@anthropic-ai/claude-code")
        );
        assert_eq!(npm_package("codex"), Some("@openai/codex"));
        assert_eq!(npm_package("opencode"), Some("@opencode/cli"));
        assert_eq!(npm_package("pi"), Some("@earendil-works/pi-coding-agent"));
        assert_eq!(npm_package("hermes"), None);
        assert_eq!(npm_package("deepseek_harness"), Some("@deepseek-ai/dsh"));
        assert_eq!(npm_package("antigravity"), None);

        let claude = update_switches("claude_code").expect("claude switches");
        assert_eq!(
            claude.env.get("DISABLE_AUTOUPDATER").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            claude.env.get("DISABLE_UPDATES").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            update_switches("opencode")
                .expect("opencode switches")
                .env
                .get("OPENCODE_DISABLE_AUTOUPDATE")
                .map(String::as_str),
            Some("1")
        );
        assert_eq!(
            update_switches("pi")
                .expect("pi switches")
                .env
                .get("PI_OFFLINE")
                .map(String::as_str),
            Some("1")
        );
        assert_eq!(
            update_switches("antigravity")
                .expect("antigravity switches")
                .env
                .get("AGY_CLI_DISABLE_AUTO_UPDATE")
                .map(String::as_str),
            Some("true")
        );
        assert!(
            update_switches("codex")
                .expect("codex switches")
                .env
                .is_empty()
        );
        assert!(
            update_switches("hermes")
                .expect("hermes switches")
                .env
                .is_empty()
        );
        assert!(
            update_switches("deepseek_harness")
                .expect("dsh switches")
                .env
                .is_empty()
        );
    }

    #[test]
    fn every_embedded_template_expands_across_all_harnesses_and_platforms() {
        let v = vars();
        for id in HARNESS_IDS {
            let item = entry(id).expect("known harness id");
            for plat in ["windows", "macos", "linux"] {
                let raw_locations = item.binary.locations.on(plat);
                assert!(
                    raw_locations.iter().all(|loc| !loc.is_empty()),
                    "{id} {plat} has empty location"
                );
                assert!(
                    item.binary
                        .beside_store
                        .on(plat)
                        .iter()
                        .all(|loc| !loc.is_empty()),
                    "{id} {plat} has empty beside_store entry"
                );
                let expanded = binary_candidates_with(id, plat, &v);
                assert_eq!(
                    expanded.len(),
                    raw_locations.len(),
                    "{id} {plat} dropped a location during expansion"
                );
                assert!(
                    home_default_on(id, plat, &v).is_some(),
                    "{id} {plat} home default failed to expand"
                );
                assert_eq!(
                    config_default_on(id, plat, &v).is_some(),
                    item.config.is_some(),
                    "{id} {plat} config default mismatch"
                );
            }
        }
    }

    #[test]
    fn unknown_platform_returns_empty_locations_and_fallback_default() {
        let v = vars();
        assert!(binary_candidates_with("claude_code", "win32", &v).is_empty());
        assert!(engines_beside_store("claude_code", "darwin").is_empty());
        assert_eq!(
            home_default_on("hermes", "win32", &v),
            Some(PathBuf::from("/home/user/.hermes"))
        );
    }

    #[test]
    fn parse_catalog_rejects_empty_and_duplicate_ids() {
        let empty = r#"{
            "schema": "vago.harness-catalog/1",
            "harnesses": [{
                "id": "",
                "display": "Bad",
                "binary": { "name": "bad", "locations": {} },
                "home": { "default": "{home}/.bad" }
            }]
        }"#;
        let err = parse_catalog(empty).expect_err("empty id must fail");
        assert!(matches!(err, CatalogError::EmptyId));
        assert!(!err.to_string().is_empty());

        let dup = r#"{
            "schema": "vago.harness-catalog/1",
            "harnesses": [
                {
                    "id": "dup",
                    "display": "First",
                    "binary": { "name": "a", "locations": {} },
                    "home": { "default": "{home}/.a" }
                },
                {
                    "id": "dup",
                    "display": "Second",
                    "binary": { "name": "b", "locations": {} },
                    "home": { "default": "{home}/.b" }
                }
            ]
        }"#;
        let dup_err = parse_catalog(dup).expect_err("duplicate id must fail");
        assert!(matches!(dup_err, CatalogError::DuplicateId(ref id) if id == "dup"));
        assert!(dup_err.to_string().contains("dup"));

        let json_err = parse_catalog("not json").expect_err("invalid json must fail");
        assert!(matches!(json_err, CatalogError::Json(_)));
        assert!(json_err.source().is_some());
    }

    #[test]
    fn config_root_with_handles_env_override_empty_fallback_and_unset() {
        let v = vars();
        assert_eq!(
            config_root_with("claude_code", Some(OsStr::new("/custom")), "linux", &v),
            Some((PathBuf::from("/custom"), "environment"))
        );
        assert_eq!(
            config_root_with("claude_code", Some(OsStr::new("")), "linux", &v),
            Some((PathBuf::from("/home/user/.claude"), "default"))
        );
        assert_eq!(
            config_root_with("claude_code", None, "linux", &v),
            Some((PathBuf::from("/home/user/.claude"), "default"))
        );
        // OpenCode has no dedicated config_env variable, so an override value is ignored.
        let xdg = Vars {
            xdg_config_home: Some(PathBuf::from("/xdg-cfg")),
            ..vars()
        };
        assert_eq!(
            config_root_with("opencode", Some(OsStr::new("/ignored")), "linux", &xdg),
            Some((PathBuf::from("/xdg-cfg/opencode"), "default"))
        );
        assert_eq!(
            config_root_with("deepseek_harness", None, "linux", &v),
            Some((PathBuf::from("/home/user/.dsh"), "default"))
        );
        assert_eq!(config_root_with("unknown", None, "linux", &v), None);
    }

    #[test]
    fn expand_handles_multiple_tokens_and_missing_xdg_fallbacks() {
        let multi = Vars {
            home: Some(PathBuf::from("/base")),
            app_data: Some(PathBuf::from("nested")),
            ..Vars::default()
        };
        assert_eq!(
            expand("{home}/{app_data}/tool", &multi),
            Some(PathBuf::from("/base/nested/tool"))
        );
        assert!(expand("{xdg_data_home}/opencode", &Vars::default()).is_none());
        assert!(expand("{xdg_config_home}/opencode", &Vars::default()).is_none());
        assert!(expand("{}/x", &multi).is_none());
    }
}
