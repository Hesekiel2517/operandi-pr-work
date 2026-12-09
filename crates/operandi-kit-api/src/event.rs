//! After-publication event data. Hosts own subscription delivery and resync.
use crate::identity::{Document, ItemId, Revision, Sequence};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    Edit,
    Undo,
    Redo,
    Load,
    Time,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    SelectionChanged,
    SceneLoaded,
    TimeChanged,
    ItemAdded {
        items: Vec<ItemId>,
    },
    /// These IDs are tombstones, so lookups may report a missing item.
    ItemRemoved {
        items: Vec<ItemId>,
    },
    Resync,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventBatch {
    pub document: Document,
    pub sequence: Sequence,
    pub revision: Revision,
    pub cause: Cause,
    pub events: Vec<Event>,
}
