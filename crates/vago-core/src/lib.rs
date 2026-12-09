//! Core library for Vago: program identity, embedded harness catalog, executable discovery,
//! portable marker reader, multi-source home resolution, and installation finder.

pub mod catalog;
pub mod exe;
pub mod finder;
pub mod home;
pub mod marker;
pub mod versions;

use serde::Serialize;

/// Canonical program name reported by `vago --identity`.
pub const NAME: &str = "vago";

/// Package version compiled into this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Machine-readable identity returned by `vago --identity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Identity {
    /// Program name (`"vago"`).
    pub name: &'static str,
    /// Package version from Cargo metadata.
    pub version: &'static str,
    /// Build target identifier (`"x86_64-pc-windows-msvc"` or `"other"`).
    pub target: &'static str,
}

impl Identity {
    /// Format the identity as a single-line JSON object.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|_| r#"{"name":"vago","version":"","target":"other"}"#.to_string())
    }
}

/// Target label reported in `--identity`, matching Mukade's convention for Muro.
#[must_use]
pub const fn build_target() -> &'static str {
    if cfg!(all(windows, target_arch = "x86_64", target_env = "msvc")) {
        "x86_64-pc-windows-msvc"
    } else {
        "other"
    }
}

/// Return the compile-time identity of this Vago build.
#[must_use]
pub const fn identity() -> Identity {
    Identity {
        name: NAME,
        version: VERSION,
        target: build_target(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_reports_name_version_and_target() {
        let id = identity();
        assert_eq!(id.name, "vago");
        assert_eq!(id.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(id.target, build_target());
        assert_eq!(
            id.to_json(),
            format!(
                "{{\"name\":\"vago\",\"version\":\"{}\",\"target\":\"{}\"}}",
                env!("CARGO_PKG_VERSION"),
                build_target()
            )
        );
    }

    #[test]
    fn json_escaping_handles_quotes_backslashes_and_controls() {
        let id = Identity {
            name: "va\"go\\x",
            version: "1.0\n\t\r",
            target: "\x07",
        };
        assert_eq!(
            id.to_json(),
            "{\"name\":\"va\\\"go\\\\x\",\"version\":\"1.0\\n\\t\\r\",\"target\":\"\\u0007\"}"
        );
    }
}
