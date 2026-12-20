//! Mesh Stacks unfolded on a rig page (node graph plan 4.9, spec NG-465).
//! A mesh node with a stack carries a ▸ mark beside its go-in mark; ▸
//! runs `operandi.graph.unfold` and the stack is drawn in a frame under
//! the node, ▾ on the frame or the node folds it back.
//!
//! Inside a frame the stack edits as in its own tab: the stack level's
//! boxes and wires join the rig canvas under keys `stk:<item>/<key>`, and
//! every gesture on them is handed to the stack level's own handler
//! (`stack_canvas.rs`) with the keys and places taken back to the
//! stack's. The panel keeps a second stack state for this,
//! [`super::schematic_ui::SchematicView::frame`]: the stack being edited
//! on the page. Clicking inside a frame makes it that stack (the frame
//! is outlined and the breadcrumb names it); clicking outside the frames
//! lets it go.
//!
//! A mesh another stack reads is wired from its rig node into the linked
//! mesh's box in the frame, so several stacks show together.

use super::schematic_canvas::RigModel;
use super::stack_canvas::{places, stack_model};
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{BoxId, BoxLook, CanvasBox, Display, Port, PortRef, Side, Wire};
use crate::node_canvas::view::Transform;
use crate::*;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use operandi_core::rigging::schematic_pages::PageId;
use operandi_core::rigging::schematic_unfold;
use operandi_core::stack_level::{self, StackGraph};
use std::collections::BTreeSet;

/// The key prefix of a box or wire drawn in a frame: `stk:<item>/<key>`.
const INNER: &str = "stk:";
/// A frame's own box: `stkframe:<item>`.
const FRAME: &str = "stkframe:";
/// The frame's title band, its margin round the stack, and the gap
/// between the mesh node and its frame, in page units.
const HEADER_H: f32 = 24.;
const PAD: f32 = 16.;
const GAP: f32 = 18.;
/// How strongly the frame's fill and title band show (as group frames).
const FRAME_FILL: f32 = 0.35;
/// The ▸ / ▾ mark's text size, in points at 100%.
const MARK_SIZE: f32 = 14.;
/// The ports that carry a linked mesh from its rig node into its box in
/// a frame (NG-465).
const LINK_OUT: &str = "stack-link";
const LINK_IN: &str = "stack-link-in";

/// One frame shown this frame.
#[derive(Clone)]
pub(crate) struct Frame {
    pub(crate) item: u64,
    /// Stack page point + `offset` = rig page point.
    pub(crate) offset: Vec2,
    /// The frame's rect on the rig page.
    pub(crate) rect: Rect,
    pub(crate) graph: StackGraph,
}

/// `stk:<item>/<key>`.
fn inner_key(item: u64, key: &str) -> String {
    format!("{INNER}{item}/{key}")
}

/// The stack and its own key of a key drawn in a frame.
pub(super) fn split(key: &str) -> Option<(u64, &str)> {
    let (item, rest) = key.strip_prefix(INNER)?.split_once('/')?;
    Some((item.parse().ok()?, rest))
}

/// The stack whose frame this is.
fn frame_item(key: &str) -> Option<u64> {
    key.strip_prefix(FRAME)?.parse().ok()
}

/// The stack a box or wire key belongs to: a frame's own box or a key in
/// it.
fn owner(key: &str) -> Option<u64> {
    split(key).map(|(i, _)| i).or_else(|| frame_item(key))
}

/// Whether a key is part of a frame.
pub(super) fn in_frame(key: &str) -> bool {
    owner(key).is_some()
}

/// A port taken back to its stack's own key.
fn port_back(p: &PortRef) -> PortRef {
    let mut p = p.clone();
    if let Some((_, key)) = split(&p.node.0) {
        p.node = BoxId::new(key);
    }
    p
}

/// What the click hit, in the stack's own keys; a frame's own box is no
/// node there (empty canvas).
fn hits_back(h: &Hits) -> Hits {
    let mut h = h.clone();
    h.node = h
        .node
        .as_ref()
        .and_then(|n| split(&n.0))
        .map(|(_, k)| BoxId::new(k));
    h.wire = h
        .wire
        .as_ref()
        .and_then(|w| split(w))
        .map(|(_, k)| k.to_owned());
    h.port = h.port.as_ref().map(port_back);
    h
}

/// The stack a hit belongs to.
fn hits_owner(h: &Hits) -> Option<u64> {
    h.node
        .as_ref()
        .and_then(|n| owner(&n.0))
        .or_else(|| h.wire.as_deref().and_then(owner))
        .or_else(|| h.port.as_ref().and_then(|p| owner(&p.node.0)))
}

/// Whether a wire from `a` to `b` may be drawn: inside one frame the
/// stack decides (as on its level); between a frame and the rig, never;
/// on the rig, the rig decides as before (always offered).
pub(super) fn accepts(frames: &[Frame], a: &PortRef, b: &PortRef) -> bool {
    match (owner(&a.node.0), owner(&b.node.0)) {
        (None, None) => true,
        (Some(x), Some(y)) if x == y => frames.iter().find(|f| f.item == x).is_some_and(|f| {
            let (from, to) = if a.side == Side::Input {
                (b, a)
            } else {
                (a, b)
            };
            let address = |p: &PortRef| format!("{}.{}", port_back(p).node.0, p.port);
            stack_level::connect(&f.graph, &address(from), &address(to)).is_ok()
        }),
        _ => false,
    }
}

/// The ▸ / ▾ mark on a mesh node's header (screen rect `r`): left of its
/// go-in mark. On a frame, in its title band's right corner.
fn mark_rect(b: &CanvasBox, r: Rect, zoom: f32) -> Rect {
    let header = b.header_h * zoom;
    if frame_item(&b.id.0).is_some() {
        let side = header.min(r.height());
        return Rect::from_min_size(pos2(r.right() - side, r.top()), vec2(side, side));
    }
    let go_in = crate::node_canvas::geometry::go_in_mark(r, header);
    Rect::from_center_size(
        go_in.center() - vec2(header * 0.8, 0.),
        vec2(header, header) * 0.8,
    )
}

/// Draws ▸ on a mesh node that can unfold, ▾ on one unfolded and on its
/// frame.
pub(super) fn paint_mark(f: &crate::node_canvas::canvas::BoxFrame, open: &BTreeSet<String>) {
    let b = f.canvas_box;
    let id = &b.id.0;
    let unfolded = match frame_item(id) {
        Some(_) => true,
        None if b.opens => open.contains(id),
        None => return,
    };
    let zoom = f.transform.zoom;
    f.painter.text(
        mark_rect(b, f.rect, zoom).center(),
        egui::Align2::CENTER_CENTER,
        if unfolded { "▾" } else { "▸" },
        egui::FontId::proportional(MARK_SIZE * zoom),
        b.look.text,
    );
}

/// The mesh node or frame whose ▸ / ▾ mark is at screen point `at`.
fn on_mark(built: &RigModel, node: &BoxId, t: Transform, at: Pos2) -> Option<String> {
    let b = built.model.boxes.iter().find(|b| &b.id == node)?;
    if !b.opens && frame_item(&b.id.0).is_none() {
        return None;
    }
    let r = t.rect_to_screen(b.page_rect());
    mark_rect(b, r, t.zoom)
        .contains(at)
        .then(|| match frame_item(&b.id.0) {
            Some(item) => format!("item:{item}"),
            None => b.id.0.clone(),
        })
}

/// A frame's own box: the title band and a faint fill under the stack.
fn frame_box(ui: &Ui, item: u64, title: String, rect: Rect, editing: bool) -> CanvasBox {
    let visuals = ui.visuals();
    CanvasBox {
        id: BoxId::new(format!("{FRAME}{item}")),
        rect: [rect.min.x, rect.min.y, rect.width(), rect.height()],
        title,
        header_h: HEADER_H,
        display: Display::Frame,
        look: BoxLook {
            fill: visuals
                .widgets
                .noninteractive
                .bg_fill
                .gamma_multiply(FRAME_FILL),
            header: Some(visuals.widgets.inactive.bg_fill.gamma_multiply(FRAME_FILL)),
            outline: visuals.widgets.noninteractive.bg_stroke.color,
            text: visuals.text_color(),
            ..BoxLook::default()
        },
        selected: editing,
        ..CanvasBox::default()
    }
}

/// A link port: a small dot nothing drags from.
fn link_port(name: &str, side: Side, y: f32, colour: Color32) -> Port {
    Port {
        name: name.into(),
        side,
        y,
        colour,
        ..Port::default()
    }
}

impl Operandi {
    /// Adds the page's unfolded stacks to the rig canvas: each frame under
    /// its mesh node, the stack's boxes and wires inside it, and a wire
    /// from each linked mesh's rig node into its box (NG-465).
    pub(super) fn stack_frames_add(&mut self, ui: &Ui, page: PageId, built: &mut RigModel) {
        self.schematic.frames.clear();
        let open = match page {
            PageId::Saved(ws) => schematic_unfold::unfolded(&self.editor.scene, ws),
            _ => BTreeSet::new(),
        };
        // The stack being edited is let go once its frame is gone.
        if let Some(item) = self.schematic.frame.item
            && !open.contains(&format!("item:{item}"))
        {
            self.schematic.frame = Default::default();
        }
        let mut frames = vec![];
        let mut inner = vec![];
        for key in &open {
            let Some(item) = key[5..].parse::<u64>().ok() else {
                continue;
            };
            let Some(node) = built
                .model
                .boxes
                .iter()
                .find(|b| &b.id.0 == key && !b.hidden)
            else {
                continue;
            };
            let Ok(g) = stack_level::build(&self.editor, item) else {
                continue;
            };
            let under = node.page_rect();
            let (frame, boxes, wires) = self.stack_frame(ui, item, &g, under);
            frames.push(frame_box(
                ui,
                item,
                self.stack_frame_title(item),
                frame.rect,
                self.schematic.frame.item == Some(item),
            ));
            inner.extend(boxes);
            for w in wires {
                built.push_display_wire(w);
            }
            self.schematic.frames.push(frame);
        }
        // Frames behind the rig's nodes, their stacks over them.
        built.model.boxes.splice(0..0, frames);
        built.model.boxes.extend(inner);
        self.stack_frames_links(built);
        self.schematic.unfolded = open;
    }

    /// One frame: where it sits under the mesh node (`under`), and the
    /// stack's boxes and wires moved into it.
    fn stack_frame(
        &self,
        ui: &Ui,
        item: u64,
        g: &StackGraph,
        under: Rect,
    ) -> (Frame, Vec<CanvasBox>, Vec<Wire>) {
        let st = &self.schematic.frame;
        let editing = st.item == Some(item);
        let none = BTreeSet::new();
        let lit: Vec<&str> = [&st.selected_wire, &st.drop_wire]
            .into_iter()
            .flatten()
            .filter(|_| editing)
            .map(String::as_str)
            .collect();
        let row = self.stack_selected_row(item);
        let model = stack_model(
            ui,
            g,
            if editing { &st.selected } else { &none },
            row.as_deref(),
            st.drag.as_ref().filter(|_| editing),
            &lit,
        );
        let bounds = model.page_bounds(|_| true);
        let bounds = if bounds.is_negative() {
            Rect::from_min_size(Pos2::ZERO, Vec2::ZERO)
        } else {
            bounds
        };
        let origin = pos2(under.left(), under.bottom() + GAP);
        let offset = origin + vec2(PAD, HEADER_H + PAD) - bounds.min;
        let rect = Rect::from_min_size(origin, bounds.size() + vec2(2. * PAD, HEADER_H + 2. * PAD));
        let boxes = model
            .boxes
            .into_iter()
            .map(|mut b| {
                b.id = BoxId::new(inner_key(item, &b.id.0));
                b.rect[0] += offset.x;
                b.rect[1] += offset.y;
                b
            })
            .collect();
        let wires = model
            .wires
            .into_iter()
            .map(|mut w| {
                w.id = inner_key(item, &w.id);
                w.from.node = BoxId::new(inner_key(item, &w.from.node.0));
                w.to.node = BoxId::new(inner_key(item, &w.to.node.0));
                w
            })
            .collect();
        let frame = Frame {
            item,
            offset,
            rect,
            graph: g.clone(),
        };
        (frame, boxes, wires)
    }

    /// `<mesh> Stack`, the frame's title.
    fn stack_frame_title(&self, item: u64) -> String {
        let name = self.editor.scene.item(item).map_or("", |i| i.name.as_str());
        format!("{name} Stack")
    }

    /// NG-465: a mesh a stack reads, when its node is on the page, is
    /// wired from that node into its box in the frame. Display only.
    fn stack_frames_links(&self, built: &mut RigModel) {
        let mut links = vec![];
        for f in &self.schematic.frames {
            for n in f.graph.nodes.iter().filter(|n| n.role == "item") {
                let rig = n.key.clone();
                if built.model.boxes.iter().any(|b| b.id.0 == rig && !b.hidden) {
                    links.push((rig, inner_key(f.item, &n.key)));
                }
            }
        }
        let colour = crate::node_canvas::port_looks::wire_colour(
            &operandi_core::nodes::graph_model::PortType::Mesh,
        );
        for (rig, linked) in links {
            for b in &mut built.model.boxes {
                let y = b.header_h / 2.;
                if b.id.0 == rig && b.port(LINK_OUT, Side::Output).is_none() {
                    b.ports.push(link_port(LINK_OUT, Side::Output, y, colour));
                } else if b.id.0 == linked && b.port(LINK_IN, Side::Input).is_none() {
                    b.ports.push(link_port(LINK_IN, Side::Input, y, colour));
                }
            }
            built.push_display_wire(Wire {
                id: format!("{INNER}link/{rig}/{linked}"),
                from: PortRef::new(&rig, LINK_OUT, Side::Output),
                to: PortRef::new(&linked, LINK_IN, Side::Input),
                colour,
                ignores_pointer: true,
                ..Wire::default()
            });
        }
    }

    /// The breadcrumb's last part on a rig page while a frame's stack is
    /// being edited (NG-465): `<mesh> Stack (unfolded)`.
    pub(crate) fn stack_frame_crumb(&self) -> Option<(u64, String)> {
        let item = self.schematic.frame.item?;
        Some((item, format!("{} (unfolded)", self.stack_frame_title(item))))
    }

    /// Runs `f` with the frame's stack state in the stack level's place,
    /// so the stack level's own handlers edit it; their lines run as one
    /// undo step, as on the level.
    fn stack_frame_run(&mut self, item: u64, f: impl FnOnce(&mut Self, &Frame, &mut Vec<String>)) {
        let Some(frame) = self
            .schematic
            .frames
            .iter()
            .find(|f| f.item == item)
            .cloned()
        else {
            return;
        };
        self.schematic.frame.open(item);
        std::mem::swap(&mut self.schematic.stack, &mut self.schematic.frame);
        let mut lines = vec![];
        f(self, &frame, &mut lines);
        self.stack_run(lines);
        std::mem::swap(&mut self.schematic.stack, &mut self.schematic.frame);
    }

    /// Hands a stack event to the stack level's handler for `item`.
    fn stack_frame_event(&mut self, item: u64, event: CanvasEvent) {
        self.stack_frame_run(item, |a, f, lines| {
            let level = stack_level::address(item);
            a.stack_event(&f.graph, &level, item, event, lines);
        });
    }

    /// A canvas event on a frame, or one that lets the edited stack go:
    /// handled here (true), or left to the rig.
    pub(super) fn stack_frames_events(
        &mut self,
        event: &CanvasEvent,
        built: &RigModel,
        (page, t, at): (PageId, Transform, Option<Pos2>),
        lines: &mut Vec<String>,
    ) -> bool {
        let offset = |a: &Self, item: u64| {
            a.schematic
                .frames
                .iter()
                .find(|f| f.item == item)
                .map_or(Vec2::ZERO, |f| f.offset)
        };
        let back = |to: &[f32; 2], d: Vec2| [to[0] - d.x, to[1] - d.y];
        match event {
            CanvasEvent::Clicked(h) => {
                return self.stack_frames_clicked(h, built, (page, t, at), lines);
            }
            CanvasEvent::BoxMoved { id, to } if let Some((item, key)) = split(&id.0) => {
                let to = back(to, offset(self, item));
                let id = BoxId::new(key);
                self.stack_frame_event(item, CanvasEvent::BoxMoved { id, to });
            }
            CanvasEvent::MoveEnded { id, from, to, end }
                if let Some((item, key)) = split(&id.0) =>
            {
                let d = offset(self, item);
                let event = CanvasEvent::MoveEnded {
                    id: BoxId::new(key),
                    from: back(from, d),
                    to: back(to, d),
                    end: *end,
                };
                self.stack_frame_event(item, event);
            }
            CanvasEvent::MoveStarted { id, .. } | CanvasEvent::OpenLevel(id)
                if !in_frame(&id.0) =>
            {
                return false;
            }
            CanvasEvent::MoveStarted { .. } => {}
            CanvasEvent::OpenLevel(id) => {
                let (item, key) = split(&id.0).unwrap_or((0, ""));
                self.stack_frame_event(item, CanvasEvent::OpenLevel(BoxId::new(key)));
            }
            CanvasEvent::WireDropped { from, lifted, drop } => {
                return self.stack_frames_wire(from, lifted.as_ref(), drop);
            }
            CanvasEvent::DoubleClicked(h) => return self.stack_frames_double(h, lines),
            CanvasEvent::ContextMenu {
                hits,
                page: p,
                screen,
            } => {
                let Some(item) = hits_owner(hits) else {
                    return false;
                };
                let d = offset(self, item);
                let event = CanvasEvent::ContextMenu {
                    hits: hits_back(hits),
                    page: *p - d,
                    screen: *screen,
                };
                self.stack_frame_event(item, event);
            }
            CanvasEvent::DeleteKey { .. } => {
                let st = &self.schematic.frame;
                let Some(item) = st
                    .item
                    .filter(|_| !st.selected.is_empty() || st.selected_wire.is_some())
                else {
                    return false;
                };
                self.stack_frame_event(item, event.clone());
            }
            // The rig's box and cut selections leave the frames alone.
            CanvasEvent::Marked { boxes, wires, op } => {
                if !boxes.iter().any(|b| in_frame(&b.0)) && !wires.iter().any(|w| in_frame(w)) {
                    return false;
                }
                let boxes: Vec<BoxId> = boxes.iter().filter(|b| !in_frame(&b.0)).cloned().collect();
                let wires: Vec<String> = wires.iter().filter(|w| !in_frame(w)).cloned().collect();
                self.schematic_marked(&boxes, &wires, *op, built, lines);
            }
            CanvasEvent::Cut { wires } if wires.iter().any(|w| in_frame(w)) => {
                let wires: Vec<String> = wires.iter().filter(|w| !in_frame(w)).cloned().collect();
                self.schematic_cut(&wires, built, lines);
            }
            CanvasEvent::MovedWith { boxes, .. } => return boxes.iter().any(|b| in_frame(&b.0.0)),
            _ => return false,
        }
        true
    }

    /// A click: on a ▸ / ▾ mark it unfolds or folds; in a frame it makes
    /// that stack the one edited and does there what it does on its
    /// level; anywhere else it lets the edited stack go and the rig
    /// handles it.
    fn stack_frames_clicked(
        &mut self,
        h: &Hits,
        built: &RigModel,
        (page, t, at): (PageId, Transform, Option<Pos2>),
        lines: &mut Vec<String>,
    ) -> bool {
        if let (Some(node), Some(at), PageId::Saved(ws)) = (&h.node, at, page)
            && h.port.is_none()
            && let Some(key) = on_mark(built, node, t, at)
        {
            lines.push(format!("operandi.graph.unfold workspace:{ws} nodes:{key}"));
            return true;
        }
        let Some(item) = hits_owner(h) else {
            if self.schematic.frame.item.is_some() {
                self.schematic.frame = Default::default();
            }
            return false;
        };
        self.schematic.selected_nodes.clear();
        self.schematic.selected_wires.clear();
        self.stack_frame_event(item, CanvasEvent::Clicked(hits_back(h)));
        true
    }

    /// A wire let go: inside one frame, the stack's (as on its level);
    /// from a frame to the rig or back, refused.
    pub(super) fn stack_frames_wire(
        &mut self,
        from: &PortRef,
        lifted: Option<&PortRef>,
        drop: &WireDrop,
    ) -> bool {
        let to = match drop {
            WireDrop::Compatible { to } | WireDrop::Incompatible { to } => Some(to),
            _ => None,
        };
        let (a, b) = (owner(&from.node.0), to.and_then(|t| owner(&t.node.0)));
        let Some(item) = a.or(b) else {
            return false;
        };
        if to.is_some() && a != b {
            self.status = "A Mesh Stack's wires stay in its frame".into();
            return true;
        }
        let event = CanvasEvent::WireDropped {
            from: port_back(from),
            lifted: lifted.map(port_back),
            drop: match drop {
                WireDrop::Compatible { to } => WireDrop::Compatible { to: port_back(to) },
                WireDrop::Incompatible { to } => WireDrop::Incompatible { to: port_back(to) },
                other => other.clone(),
            },
        };
        self.stack_frame_event(item, event);
        true
    }

    /// A double-click on a frame's title opens its stack in a tab
    /// (NG-465); on a box in it, what it does on the level.
    fn stack_frames_double(&mut self, h: &Hits, lines: &mut Vec<String>) -> bool {
        let Some(node) = &h.node else {
            return false;
        };
        if let Some(item) = frame_item(&node.0) {
            lines.push(format!("operandi.graph.openLevel level:stack:{item}"));
            return true;
        }
        let Some((item, _)) = split(&node.0) else {
            return false;
        };
        self.stack_frame_event(item, CanvasEvent::DoubleClicked(hits_back(h)));
        true
    }

    /// The edited stack's menus and Add browser, and Tab over its frame
    /// (NG-170, NG-288), as on its level. Called once a frame.
    pub(super) fn stack_frames_popups(&mut self, ui: &Ui, t: Transform, over: bool) {
        let Some(item) = self.schematic.frame.item else {
            return;
        };
        let Some(frame) = self
            .schematic
            .frames
            .iter()
            .find(|f| f.item == item)
            .cloned()
        else {
            return;
        };
        if let Some(p) = ui.ctx().pointer_latest_pos() {
            self.schematic.frame.pointer = p;
            self.schematic.frame.pointer_page = t.to_page(p) - frame.offset;
        }
        let inside = ui
            .ctx()
            .pointer_latest_pos()
            .is_some_and(|p| t.rect_to_screen(frame.rect).contains(p));
        if over
            && inside
            && self.schematic.frame.add_to.is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            let to = self.schematic.frame.tab_target(&frame.graph);
            let screen = self.schematic.frame.pointer;
            self.stack_frame_run(item, |a, _, _| a.stack_add_open(to, screen));
        }
        self.stack_frame_run(item, |a, f, lines| {
            let level = stack_level::address(item);
            lines.extend(a.stack_menu(ui, &f.graph, &level, item));
            let at = places(&f.graph);
            let more = a.stack_add_browser(ui.ctx(), &f.graph, &at, &level);
            lines.extend(more);
        });
    }
}

#[cfg(test)]
pub(super) fn frame_key(item: u64) -> String {
    format!("{FRAME}{item}")
}

#[cfg(test)]
pub(super) fn key_in(item: u64, key: &str) -> String {
    inner_key(item, key)
}
