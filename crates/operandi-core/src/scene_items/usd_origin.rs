//! Where an item imported from USD came from (docs/USD_DIRECTION.md,
//! "An item's USD origin"; roadmap step 3, #227).
//!
//! Only USD import sets `Item::usd_origin`. It stays with the item through
//! save and reopen, undo and redo, edits, renames and cut and paste, and is
//! left off every copy (Duplicate, same-scene paste, instances, merges,
//! split pieces): a copy is a new item, not the same prim. At most one item
//! in a scene stands for a given prim ([`Scene::drop_repeated_usd_origins`]).
//! Override export (step 5) relies on that.
use crate::Scene;
use serde::{Deserialize, Serialize};

/// Where an imported item came from in USD.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsdOrigin {
    /// The file that was opened (the stage's root layer). Saved
    /// project-relative like other file paths (project_paths.rs).
    pub file: String,
    /// The prim's path on that composed stage, e.g. "/World/Set/Chair_01".
    pub prim: String,
    /// The arcs that brought the prim in, outermost first. Empty when the
    /// prim is defined in the opened file itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcs: Vec<UsdArc>,
    /// Variant selections made in Operandi for prims of this file (step 6,
    /// #230): prim path, then variant set, then the chosen variant. Every
    /// item from the file holds the same map, so the file can be composed
    /// again as it shows. Empty when the file's own selections stand.
    #[serde(default, skip_serializing_if = "VariantSelections::is_empty")]
    pub selections: VariantSelections,
    /// The prim has payloads (step 6, #230): they can be unloaded.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub payload: bool,
    /// Its payloads are left out: nothing from them is in the scene, and
    /// the item shows this box (its own space, `[min, max]`) instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unloaded: Option<[glam::DVec3; 2]>,
}

/// Prim path, then variant set, then the chosen variant.
pub type VariantSelections =
    std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>;

/// One composition arc on the way from the opened file to the prim.
/// Asset paths are relative to the opened file's folder ("./chair.usda")
/// when they lie below it, otherwise as the file names them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum UsdArc {
    /// From a sublayer of the opened file (or of a referenced file).
    Sublayer { layer: String },
    /// Through a reference: the file (empty for an internal reference) and
    /// the prim it targets in that file.
    Reference { asset: String, prim: String },
    /// Through a payload, as for a reference.
    Payload { asset: String, prim: String },
    /// Under a variant set's selection.
    Variant { set: String, selection: String },
}

impl UsdOrigin {
    /// Whether the prim is `path` or lies below it.
    pub fn at_or_below(&self, path: &str) -> bool {
        self.prim == path
            || (self.prim.starts_with(path)
                && (path == "/" || self.prim[path.len()..].starts_with('/')))
    }

    /// Whether `self` and `other` stand for the same prim.
    pub fn same_prim(&self, other: &UsdOrigin) -> bool {
        self.file == other.file && self.prim == other.prim
    }

    /// The read-only Properties line, e.g. "From USD: set.usda,
    /// /World/Chair_01 (reference to chair.usda)".
    pub fn describe(&self) -> String {
        let file = file_name(&self.file);
        let arcs: Vec<String> = self.arcs.iter().map(UsdArc::describe).collect();
        if arcs.is_empty() {
            format!("From USD: {file}, {}", self.prim)
        } else {
            format!("From USD: {file}, {} ({})", self.prim, arcs.join(", "))
        }
    }
}

impl UsdArc {
    fn describe(&self) -> String {
        match self {
            UsdArc::Sublayer { layer } => format!("sublayer {}", file_name(layer)),
            UsdArc::Reference { asset, prim } if asset.is_empty() => {
                format!("reference to {prim}")
            }
            UsdArc::Reference { asset, .. } => format!("reference to {}", file_name(asset)),
            UsdArc::Payload { asset, prim } if asset.is_empty() => format!("payload {prim}"),
            UsdArc::Payload { asset, .. } => format!("payload {}", file_name(asset)),
            UsdArc::Variant { set, selection } => format!("variant {set} = {selection}"),
        }
    }
}

/// The last part of a path, either slash.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl Scene {
    /// Takes the origin off every item that repeats an earlier item's prim,
    /// so at most one item stands for each prim. Items earlier in the list
    /// keep theirs. Paste calls this: a cut item pasted back keeps its
    /// origin, a copy pasted next to its original doesn't.
    pub fn drop_repeated_usd_origins(&mut self) {
        let mut seen: Vec<UsdOrigin> = Vec::new();
        for item in &mut self.items {
            let Some(origin) = item.usd_origin.as_deref() else {
                continue;
            };
            if seen.iter().any(|o| o.same_prim(origin)) {
                item.usd_origin = None;
            } else {
                seen.push(origin.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chair() -> UsdOrigin {
        UsdOrigin {
            file: "/shots/set.usda".into(),
            prim: "/World/Chair_01".into(),
            arcs: vec![UsdArc::Reference {
                asset: "./chair.usda".into(),
                prim: "/Chair".into(),
            }],
            selections: Default::default(),
            payload: false,
            unloaded: None,
        }
    }

    #[test]
    fn the_properties_line_names_the_file_prim_and_arcs() {
        assert_eq!(
            chair().describe(),
            "From USD: set.usda, /World/Chair_01 (reference to chair.usda)"
        );
        let plain = UsdOrigin {
            arcs: Vec::new(),
            ..chair()
        };
        assert_eq!(plain.describe(), "From USD: set.usda, /World/Chair_01");
    }

    #[test]
    fn arcs_save_with_their_kind() {
        let json = serde_json::to_string(&chair()).unwrap();
        assert_eq!(
            json,
            r#"{"file":"/shots/set.usda","prim":"/World/Chair_01","arcs":[{"kind":"reference","asset":"./chair.usda","prim":"/Chair"}]}"#
        );
        assert_eq!(serde_json::from_str::<UsdOrigin>(&json).unwrap(), chair());
    }
}
