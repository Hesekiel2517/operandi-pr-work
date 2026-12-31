//! Identities crossing the API boundary. A number is only meaningful in its typed scope.
#[cfg(feature = "wire")]
use serde::{Deserialize, Serialize};

macro_rules! identity {
    ($($(#[$meta:meta])* $name:ident),* $(,)?) => {
        $(
            $(#[$meta])*
            #[repr(C)]
            #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
            #[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
            #[cfg_attr(feature = "wire", serde(transparent))]
            pub struct $name(pub u64);
        )*
    };
}

identity!(
    /// Changes on every enable, including replacement and reload.
    KitGeneration,
    /// Identifies one live document or staged copy. Never saved.
    Document,
    /// Identifies a published state within a document.
    Revision,
    /// Identifies one immutable read at a revision, time and evaluation purpose.
    Snapshot,
    /// Durable identity within one scene.
    ItemId,
    /// Identifies the surface that supplied a hit.
    SurfaceId,
    /// Identifies connectivity for that surface.
    TopologyGeneration,
    /// Identifies a tool activation through drop or cancel.
    ToolSession,
    /// Identifies one view instance, including a torn-off view.
    ViewInstance,
    /// Identifies a widget within a view instance.
    WidgetId,
    /// Identifies a named hit region within a tool session.
    HandleId,
    /// Identifies one observer registration in a document and kit generation.
    Subscription,
    /// Identifies one input within a live kit generation.
    Sequence,
);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "wire", serde(deny_unknown_fields))]
pub struct RequestStamp {
    pub generation: KitGeneration,
    pub document: Document,
    pub sequence: Sequence,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "wire", serde(deny_unknown_fields))]
pub struct SnapshotBasis {
    pub document: Document,
    pub snapshot: Snapshot,
    pub revision: Revision,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "wire", serde(deny_unknown_fields))]
pub struct ElementBasis {
    pub item: ItemId,
    pub surface: SurfaceId,
    pub topology: TopologyGeneration,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "wire", serde(rename_all = "snake_case"))]
pub enum ElementKind {
    Vertex,
    Edge,
    Polygon,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "wire", derive(Serialize, Deserialize))]
#[cfg_attr(feature = "wire", serde(deny_unknown_fields))]
pub struct Element {
    pub basis: ElementBasis,
    pub kind: ElementKind,
    pub index: u32,
}
