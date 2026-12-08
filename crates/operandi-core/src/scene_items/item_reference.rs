//! What a Reference item links to (`Item::reference`; USD roadmap step 4,
//! #228). The data only: reading the file, showing its items and the
//! edits live in `reference_item.rs` (filed with presets, which it uses).
use serde::{Deserialize, Serialize};

/// What a Reference item links to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    /// The referenced file. Saved project-relative like other file paths.
    pub file: String,
}
