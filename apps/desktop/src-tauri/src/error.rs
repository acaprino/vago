//! Structured errors returned by Tauri commands to the desktop UI.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Error payload passed from Rust commands to the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CmdError {
    /// Machine-readable category: `not_found`, `refused`, or `failed`.
    pub kind: String,
    /// Human-readable cause and recovery hint.
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
}

impl CmdError {
    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            kind: "not_found".to_string(),
            message: message.into(),
            exit_code: Some(2),
        }
    }

    pub fn refused(message: impl Into<String>) -> Self {
        Self {
            kind: "refused".to_string(),
            message: message.into(),
            exit_code: None,
        }
    }

    pub fn failed(message: impl Into<String>, exit_code: Option<i32>) -> Self {
        Self {
            kind: "failed".to_string(),
            message: message.into(),
            exit_code,
        }
    }
}

impl fmt::Display for CmdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

pub type CmdResult<T> = Result<T, CmdError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_format_omits_missing_exit_code() {
        let value = serde_json::to_value(CmdError::failed("cli failed", None)).unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "kind": "failed", "message": "cli failed" })
        );

        let not_found = serde_json::to_value(CmdError::not_found("missing")).unwrap();
        assert_eq!(
            not_found,
            serde_json::json!({ "kind": "not_found", "message": "missing", "exit_code": 2 })
        );
    }
}
