//! Pure version metadata, verified pins, and offline feed parsers for `vago versions` and
//! `vago list --check-updates`.
//!
//! `vago-core` performs no network I/O itself: the CLI fetches raw JSON bytes from the
//! configured upstream source and hands them to the parsers here.

use crate::catalog;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Schema identifier of `vago versions <harness> --json`.
pub const VERSIONS_SCHEMA: &str = "vago.versions/1";

/// Upstream feed kind used by `vago versions` and `vago list --check-updates`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedKind {
    NpmRegistry,
    GithubTags,
    AntigravityManifest,
}

/// Static upstream feed descriptor and last verified version from `docs/superpowers/specs/2026-12-08-vago-harness-facts.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionSource {
    pub harness: &'static str,
    pub kind: FeedKind,
    pub url: String,
    pub verified_version: Option<&'static str>,
}

/// Machine-readable report returned by `vago versions <harness> --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionsReport {
    pub schema: String,
    pub harness: String,
    pub display: String,
    pub source_url: String,
    pub verified_version: Option<String>,
    pub latest: Option<String>,
    pub versions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl VersionsReport {
    /// Serialize this report to formatted JSON.
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

/// Return the upstream version feed URL and last verified version for `harness` on `platform`.
#[must_use]
pub fn source_for(harness: &str, platform: &str) -> Option<VersionSource> {
    let entry = catalog::entry(harness)?;
    if let Some(pkg) = entry.npm_package.as_deref() {
        let verified = match harness {
            "claude_code" => Some("2.1.332"),
            "codex" => Some("0.172.0"),
            "opencode" => Some("2.4.2"),
            "pi" => Some("1.7.0"),
            "deepseek_harness" => Some("0.2.2-rc.5"),
            _ => None,
        };
        return Some(VersionSource {
            harness: static_harness_id(harness)?,
            kind: FeedKind::NpmRegistry,
            url: format!("https://registry.npmjs.org/{pkg}"),
            verified_version: verified,
        });
    }
    match harness {
        "hermes" => Some(VersionSource {
            harness: "hermes",
            kind: FeedKind::GithubTags,
            url: "https://api.github.com/repos/NousResearch/hermes-agent/tags?per_page=30"
                .to_string(),
            verified_version: Some("0.23.5"),
        }),
        "antigravity" => {
            let manifest_platform = match platform {
                "windows" => "windows_amd64",
                "macos" => "darwin_arm64",
                _ => "linux_amd64",
            };
            Some(VersionSource {
                harness: "antigravity",
                kind: FeedKind::AntigravityManifest,
                url: format!(
                    "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{manifest_platform}.json"
                ),
                verified_version: Some("1.5.19"),
            })
        }
        _ => None,
    }
}

fn static_harness_id(id: &str) -> Option<&'static str> {
    catalog::HARNESS_IDS
        .iter()
        .copied()
        .find(|&known| known == id)
}

/// Parse an npm registry package document (`dist-tags.latest` and recent versions).
pub fn parse_npm_registry(
    json: &str,
    max_versions: usize,
) -> Result<(Option<String>, Vec<String>), String> {
    let doc: serde_json::Value =
        serde_json::from_str(json).map_err(|err| format!("invalid npm registry JSON: {err}"))?;
    let latest = doc
        .get("dist-tags")
        .and_then(|tags| tags.get("latest"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);

    let mut versions: Vec<String> = doc
        .get("versions")
        .and_then(serde_json::Value::as_object)
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default();
    if versions.is_empty()
        && let Some(ref l) = latest
    {
        versions.push(l.clone());
    }
    // Order newest first by numeric semver components (with `dist-tags.latest` promoted to front).
    versions.sort_by(|a, b| compare_versions_desc(a, b, latest.as_deref()));
    versions.truncate(max_versions);
    Ok((latest, versions))
}

fn compare_versions_desc(a: &str, b: &str, latest: Option<&str>) -> std::cmp::Ordering {
    if latest == Some(a) && latest != Some(b) {
        return std::cmp::Ordering::Less;
    }
    if latest == Some(b) && latest != Some(a) {
        return std::cmp::Ordering::Greater;
    }
    let ka = semver_sort_key(a);
    let kb = semver_sort_key(b);
    kb.cmp(&ka).then_with(|| b.cmp(a))
}

fn semver_sort_key(ver: &str) -> (u64, u64, u64, bool, String) {
    let trimmed = ver.strip_prefix('v').unwrap_or(ver);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (trimmed, None),
    };
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    // Stable releases (`pre.is_none()`) sort above pre-releases of the same core version.
    (
        major,
        minor,
        patch,
        pre.is_none(),
        pre.unwrap_or("").to_string(),
    )
}

/// Parse a GitHub `/tags` JSON array, filtering semver tags `v<major>.<minor>.<patch>` and
/// ignoring date tags such as `v2026.9.24`.
pub fn parse_github_semver_tags(
    json: &str,
    max_versions: usize,
) -> Result<(Option<String>, Vec<String>), String> {
    let items: Vec<serde_json::Value> =
        serde_json::from_str(json).map_err(|err| format!("invalid GitHub tags JSON: {err}"))?;
    let mut unique = BTreeSet::new();
    let mut versions = Vec::new();
    for item in items {
        let Some(name) = item.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if let Some(ver) = strip_semver_tag(name)
            && unique.insert(ver.clone())
        {
            versions.push(ver);
        }
    }
    versions.truncate(max_versions);
    let latest = versions.first().cloned();
    Ok((latest, versions))
}

/// Parse an Antigravity CLI updater manifest JSON (`{"version": "1.5.26", ...}`).
pub fn parse_antigravity_manifest(json: &str) -> Result<(Option<String>, Vec<String>), String> {
    let doc: serde_json::Value =
        serde_json::from_str(json).map_err(|err| format!("invalid manifest JSON: {err}"))?;
    let latest = doc
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let versions = latest.iter().cloned().collect();
    Ok((latest, versions))
}

/// Parse raw feed JSON according to `kind`.
pub fn parse_feed(
    kind: FeedKind,
    json: &str,
    max_versions: usize,
) -> Result<(Option<String>, Vec<String>), String> {
    match kind {
        FeedKind::NpmRegistry => parse_npm_registry(json, max_versions),
        FeedKind::GithubTags => parse_github_semver_tags(json, max_versions),
        FeedKind::AntigravityManifest => parse_antigravity_manifest(json),
    }
}

fn strip_semver_tag(tag: &str) -> Option<String> {
    let body = tag.strip_prefix('v')?;
    let mut parts = body.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    let patch = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    // Exclude 4-digit calendar year tags such as `v2026.9.24`.
    if major.len() > 3 || major.is_empty() || minor.is_empty() || patch.is_empty() {
        return None;
    }
    if [major, minor, patch]
        .iter()
        .all(|p| p.bytes().all(|b| b.is_ascii_digit()))
    {
        Some(body.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_exists_for_all_seven_harnesses() {
        for id in catalog::HARNESS_IDS {
            let src = source_for(id, "windows").expect("feed for harness");
            assert_eq!(src.harness, *id);
            assert!(src.url.starts_with("https://"));
            assert!(src.verified_version.is_some());
        }
        assert!(source_for("unknown_harness", "linux").is_none());
    }

    #[test]
    fn parses_npm_github_and_antigravity_feeds_offline() {
        let npm = r#"{"dist-tags":{"latest":"2.1.10"},"versions":{"2.1.2":{},"2.1.9":{},"2.1.10":{},"2.1.10-rc.1":{}}}"#;
        let (latest, list) = parse_npm_registry(npm, 3).unwrap();
        assert_eq!(latest.as_deref(), Some("2.1.10"));
        assert_eq!(list, vec!["2.1.10", "2.1.10-rc.1", "2.1.9"]);

        let gh =
            r#"[{"name":"v2026.9.24"},{"name":"v0.23.5"},{"name":"v0.23.4"},{"name":"notes"}]"#;
        let (latest, list) = parse_github_semver_tags(gh, 10).unwrap();
        assert_eq!(latest.as_deref(), Some("0.23.5"));
        assert_eq!(list, vec!["0.23.5", "0.23.4"]);

        let agy = r#"{"version":"1.5.26","url":"https://example.invalid/agy.exe"}"#;
        let (latest, list) = parse_antigravity_manifest(agy).unwrap();
        assert_eq!(latest.as_deref(), Some("1.5.26"));
        assert_eq!(list, vec!["1.5.26"]);
    }
}
