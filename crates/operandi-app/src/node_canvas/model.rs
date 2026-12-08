//! What a level hands the canvas each frame: boxes with ports, wires
//! between ports and stubs for wires that leave the view. The level builds
//! it from scene data every time (or caches it by its own revision hash);
//! the canvas never stores a copy (docs/ONE_SCHEMATIC_HANDOFF.md, "the
//! graph is a view, never a copy").
//!
//! Sizes and port rows are in page units and come from the level, since
//! each editor has its own (the Schematic from core's `Metrics`).
use eframe::egui::{Rect, pos2, vec2};

/// A box's name as its level knows it ("item:3", a board view name, a
/// graph node's index).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BoxId(pub String);

impl BoxId {
    pub(crate) fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
}

/// Which edge of a box a port sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Side {
    /// The left edge: wires arrive here.
    Input,
    /// The right edge: wires leave here.
    Output,
}

/// One port of one box.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct PortRef {
    pub node: BoxId,
    pub port: String,
    pub side: Side,
}

impl PortRef {
    pub(crate) fn new(node: impl Into<String>, port: impl Into<String>, side: Side) -> Self {
        Self {
            node: BoxId::new(node),
            port: port.into(),
            side,
        }
    }
}

/// A port row on a box.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Port {
    /// What events name it by.
    pub name: String,
    pub side: Side,
    /// Its centre, in page units below the box's top edge.
    pub y: f32,
}

/// One box. `rect` is in page units: `[x, y, width, height]`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CanvasBox {
    pub id: BoxId,
    pub rect: [f32; 4],
    pub ports: Vec<Port>,
    /// Hidden boxes are not drawn and are never hit (NE-07); wires to them
    /// end in stubs.
    pub hidden: bool,
}

impl CanvasBox {
    /// The box's place on the page.
    pub(crate) fn page_rect(&self) -> Rect {
        let [x, y, w, h] = self.rect;
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    pub(crate) fn port(&self, name: &str, side: Side) -> Option<&Port> {
        self.ports.iter().find(|p| p.name == name && p.side == side)
    }
}

/// A wire from an output port to an input port.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Wire {
    /// What events name it by.
    pub id: String,
    pub from: PortRef,
    pub to: PortRef,
}

/// A mark at a port for a wire whose other end isn't shown: off the page
/// (SC-14) or on a hidden box (NE-07).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stub {
    /// What events name it by (the Schematic: the other node; the board:
    /// the hidden box).
    pub id: String,
    pub at: PortRef,
}

/// Everything one canvas shows in one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CanvasModel {
    /// In drawing order: a later box is drawn over, and wins hits over,
    /// an earlier one.
    pub boxes: Vec<CanvasBox>,
    pub wires: Vec<Wire>,
    pub stubs: Vec<Stub>,
}

impl CanvasModel {
    pub(crate) fn index_of(&self, id: &BoxId) -> Option<usize> {
        self.boxes.iter().position(|b| &b.id == id)
    }

    /// The page area the boxes `keep` accepts cover, for Fit (SC-66);
    /// `Rect::NOTHING` when none does.
    pub(crate) fn page_bounds(&self, keep: impl Fn(&CanvasBox) -> bool) -> Rect {
        self.boxes
            .iter()
            .filter(|b| keep(b))
            .fold(Rect::NOTHING, |bounds, b| bounds.union(b.page_rect()))
    }
}
