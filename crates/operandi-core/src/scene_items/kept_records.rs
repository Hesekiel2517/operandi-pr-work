//! The records of an imported LXO that Operandi has no item or setting
//! for, kept as the file had them (lxo/kept.rs gathers them; kits read
//! them through `operandi.scene.snapshot lxo:true`). The types live with
//! the scene, which saves them.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A channel value as the file stores it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum KeptValue {
    Number(f64),
    Text(String),
}

/// An item link (`LINK`): graph, the linked item's file id, ordinal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptLink {
    pub graph: String,
    pub to: u32,
    pub ordinal: u32,
}

/// A channel link (`CLNK`) leaving the item: from its channel `from`
/// into channel `to_channel` of item `to`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptChannelLink {
    pub graph: String,
    pub from: String,
    pub to: u32,
    pub to_channel: String,
}

/// One item record of the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptItem {
    /// The item's reference id in the file.
    pub id: u32,
    /// The item type (`material.octaneRenderer`, `cmOctaneUniversalmat`).
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The Operandi item it became, if it became one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub channels: BTreeMap<String, KeptValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<KeptLink>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_links: Vec<KeptChannelLink>,
    /// Gradient channels: name → keys `[position, value]` in order.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub gradients: BTreeMap<String, Vec<[f64; 2]>>,
    /// Keyed channels: name → keys `[seconds, value]` in order (the
    /// curve's tangents are left out). `channels` has the value the file
    /// stores beside the keys.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<String, Vec<[f64; 2]>>,
}

/// The kept records of the scene's LXO import, in file id order. Shared:
/// undo keeps whole-scene copies, and the records never change after the
/// import, so every copy points at one list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Where they came from (the file's name), for the kit's messages.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "shared::is_empty", with = "shared")]
    pub items: std::sync::Arc<Vec<KeptItem>>,
}

/// Serde for the shared list: written and read as a plain list.
mod shared {
    use super::KeptItem;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::sync::Arc;
    pub fn is_empty(v: &Arc<Vec<KeptItem>>) -> bool {
        v.is_empty()
    }
    pub fn serialize<S: Serializer>(v: &Arc<Vec<KeptItem>>, s: S) -> Result<S::Ok, S::Error> {
        v.as_slice().serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<KeptItem>>, D::Error> {
        Vec::<KeptItem>::deserialize(d).map(Arc::new)
    }
}

impl Kept {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Whether any kept item has a type starting with `prefix`.
    pub fn has_kind_prefix(&self, prefix: &str) -> bool {
        self.items.iter().any(|i| i.kind.starts_with(prefix))
    }
}
