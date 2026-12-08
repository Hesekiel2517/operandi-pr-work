//! Model kinds on export (issue #226), so pipeline tools can treat an
//! export as an asset: USD's model hierarchy.
//!
//! The rule:
//! - `/root` is an `assembly`.
//! - An item directly under `/root`, or under a `group` item, is
//!   - a `component` when it holds geometry of its own (a mesh, curves, a
//!     Mesh Instance or a PointInstancer),
//!   - a `group` when it holds none of its own but an item below it does,
//!   - nothing when there's no geometry at or below it (cameras, lights,
//!     empty locators).
//! - Nothing below a `component`, or below a prim without a kind, has a
//!   kind: a component holds no models, and USD's model hierarchy must run
//!   unbroken from the root.
//! - `_materials`, `_prototypes` and `Environment` have none.
use crate::plan::XformPrim;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Assembly,
    Group,
    Component,
}

impl Kind {
    /// The USD kind token.
    pub fn token(self) -> &'static str {
        match self {
            Kind::Assembly => "assembly",
            Kind::Group => "group",
            Kind::Component => "component",
        }
    }

    /// True when the items below a prim of this kind may have kinds too.
    pub fn holds_models(self) -> bool {
        matches!(self, Kind::Assembly | Kind::Group)
    }
}

/// The kind of the item prim `prim` when its parent holds models (see the
/// module notes); `None` when it gets none.
pub fn item_kind(prim: &XformPrim) -> Option<Kind> {
    if own_geometry(prim) {
        Some(Kind::Component)
    } else if prim.children.iter().any(geometry_below) {
        Some(Kind::Group)
    } else {
        None
    }
}

fn own_geometry(prim: &XformPrim) -> bool {
    !prim.meshes.is_empty()
        || !prim.curves.is_empty()
        || prim.instance.is_some()
        || !prim.instancers.is_empty()
}

fn geometry_below(prim: &XformPrim) -> bool {
    own_geometry(prim) || prim.children.iter().any(geometry_below)
}
