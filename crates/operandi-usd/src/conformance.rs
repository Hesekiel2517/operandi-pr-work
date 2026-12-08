//! Checking exported USD against OpenUSD's own rules (issue #226).
//!
//! [`validate`] runs OpenUSD's validation framework (UsdValidation, the
//! validators `usdchecker` runs) through the bridge, so the conformance
//! tests need no Python. The sample exports it checks are written by
//! `conformance_tests.rs` and kept in `fixtures/usd/conformance`, where
//! cloud CI checks them again with `usdchecker` from `usd-core`
//! (docs/USD_CONFORMANCE.md).
use operandi_core::Result;
use serde::Deserialize;
use std::path::Path;

/// One thing a validator reported.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Finding {
    /// The validator's name ("usdGeomValidators:SubsetFamilies"), or
    /// "TfError" for an error OpenUSD raised while opening the file.
    pub validator: String,
    /// "error", "warning" or "info".
    #[serde(rename = "type")]
    pub severity: String,
    pub message: String,
    /// Prim and property paths it's about.
    pub sites: Vec<String>,
}

impl Finding {
    pub fn is_error(&self) -> bool {
        self.severity == "error"
    }
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} [{}] {}", self.severity, self.validator, self.message)?;
        if !self.sites.is_empty() {
            write!(f, " at {}", self.sites.join(", "))?;
        }
        Ok(())
    }
}

/// Validates the USD file at `path` (.usd, .usda, .usdc or .usdz).
pub fn validate(path: &Path) -> Result<Vec<Finding>> {
    #[cfg(feature = "usd")]
    {
        let json = crate::ffi::validate(path)?;
        serde_json::from_str(&json).map_err(|e| format!("Unreadable validation report: {e}"))
    }
    #[cfg(not(feature = "usd"))]
    {
        let _ = path;
        Err("This build of Operandi doesn't include USD support".into())
    }
}
