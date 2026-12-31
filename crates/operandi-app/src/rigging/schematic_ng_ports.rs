//! Nodegraph ports in the rig Schematic (node graph plan 1.4, #1386;
//! NG-64..66, NG-127c, NG-188). A wire from an output dropped on empty
//! background asks for the new port's name and scope (local or global;
//! Sylvain, 2026-12-15); Create makes the port with its receiving instance
//! where the wire was dropped, in one undo step.
//!
//! An instance is drawn as its dot, ringed with a dashed circle, and the
//! port's name (NG-127c); a global port's ring is wider. It moves like a
//! node. Delete on a giving instance removes it; on the receiving one it
//! leaves the port unbound (NG-69): the other instances stay, hollow and
//! dim, until an output's wire is let go on the background and *Bind* is
//! picked. Hovering an instance lights the port's other instances and its
//! source, and a selected instance shows the port's properties.
//!
//! Its wires behave as any other (NG-130c): picked, lit, bent by elbows,
//! cut and deleted. The receiving one gone, the port is unbound; a giving
//! one gone, that input is no longer fed.

use crate::node_canvas::canvas::BoxFrame;
use crate::node_canvas::model::{
    BoxId, BoxLook, CanvasBox, Display, Port, PortDrag, PortRef, Side, Wire,
};
use crate::*;
use operandi_core::rigging::composed_ports;
use operandi_core::rigging::graph_port_attach::{self, LABEL_GAP, LABEL_SIZE, pin_size};
use operandi_core::rigging::graph_ports::{self, GraphPort};
use operandi_core::rigging::schematic_elbows;
use operandi_core::schematic_layout::ADD;
use operandi_core::schematic_pages::{PageId, PageView};
use std::collections::{BTreeMap, BTreeSet};

/// A port to make from an output (NG-188).
#[derive(Clone, Debug)]
pub(crate) struct PortDraft {
    /// The output it is made from.
    pub(crate) from: PortRef,
    /// Where the wire was dropped, on the page.
    pub(crate) at: [f32; 2],
    pub(crate) name: String,
    pub(crate) global: bool,
}

/// The instance's port name on its box: a receiving one's input, a
/// giving one's output.
const IN_PORT: &str = "in";
const OUT_PORT: &str = "out";
/// The dashed ring around the instance's dot: radius, dash and gap, in
/// page units, and how much wider a global port's ring is (NG-127c).
const RING_RADIUS: f32 = 8.;
const RING_DASH: f32 = 2.5;
const RING_GAP: f32 = 2.;
const RING_GLOBAL: f32 = 2.5;
const RING_STROKE: f32 = 1.2;
/// The port properties box's width, and its room from the canvas's
/// edges, in points.
const PROPS_W: f32 = 200.;
const PROPS_MARGIN: f32 = 8.;

/// One instance's box: a receiving one takes the source on its left, a
/// giving one feeds inputs from its right (NG-65, NG-127c).
fn instance_box(
    ui: &Ui,
    p: &GraphPort,
    n: usize,
    colour: Color32,
    selected: bool,
    (vertical, bound): (bool, bool),
) -> CanvasBox {
    let i = &p.instances[n];
    let [w, h] = pin_size(&p.name, vertical);
    let visuals = ui.visuals();
    let (name, side, drag) = if i.receiving {
        (IN_PORT, Side::Input, PortDrag::None)
    } else {
        (OUT_PORT, Side::Output, PortDrag::StartWire)
    };
    CanvasBox {
        display: Display::Pin,
        raised: false,
        banks: None,
        resize_min: None,
        value_w: 0.,
        id: BoxId::new(graph_ports::instance_key(p.id, n)),
        rect: [i.x, i.y, w, h],
        ports: vec![Port {
            shape: Default::default(),
            name: name.to_owned(),
            side,
            y: h / 2.,
            label: None,
            indent: 0.,
            label_colour: None,
            colour,
            drag,
            drops_ignored: true,
            removable: false,
            declared: true,
            button: false,
            value: None,
        }],
        hidden: false,
        title: p.name.clone(),
        icon: None,
        header_h: h,
        look: BoxLook {
            strip: None,
            fill: visuals.extreme_bg_color,
            header: None,
            outline: visuals.widgets.noninteractive.bg_stroke.color,
            // NG-127c: an unbound instance's name is dim.
            text: if bound {
                visuals.text_color()
            } else {
                visuals.weak_text_color()
            },
            locked: false,
            pinned: false,
            ..BoxLook::default()
        },
        selected,
        movable: true,
        opens: false,
    }
}

/// The ring's outer radius at zoom 1, global or not.
fn ring_radius(global: bool) -> f32 {
    RING_RADIUS + if global { RING_GLOBAL } else { 0. }
}

/// A feed's node and channel.
fn split_feed(f: &str) -> Option<(&str, &str)> {
    f.split_once('|')
}

/// Adds the page's port instances: a receiving one wired from its source,
/// giving ones wired to the inputs they feed. The rig wires they stand for
/// (source to each fed input) aren't drawn (NG-67).
pub(super) fn add_instances(
    ui: &Ui,
    look: &super::schematic_display::NodeLook,
    view: &PageView,
    page: PageId,
    (selected, picked_wires): (&BTreeSet<String>, &BTreeSet<String>),
    (vertical, links, hovered): (bool, bool, Option<u64>),
    built: &mut super::schematic_canvas::RigModel,
) {
    let PageId::Saved(ws) = page else {
        return;
    };
    let shown = |k: &str| view.positions.contains_key(k);
    for p in graph_ports::ports(look.scene) {
        let bound = p.is_bound(&view.schematic);
        let source = view
            .schematic
            .nodes
            .iter()
            .find(|n| bound && n.key == p.node);
        let colour = source.map_or(ui.visuals().weak_text_color(), |n| {
            crate::node_canvas::port_icons::card_colour(&look.port_type(n, &p.channel, true))
        });
        // NG-127c: hovering an instance lights its source too.
        if hovered == Some(p.id)
            && let Some(b) = built.model.boxes.iter_mut().find(|b| b.id.0 == p.node)
        {
            b.look.outline = crate::theme::orange();
        }
        // NG-127d: the receiving instance's link to each giving one here.
        let receiving = p
            .instances
            .iter()
            .position(|i| i.receiving && i.workspace == ws);
        if let (true, Some(r)) = (links, receiving) {
            for (n, _) in p
                .instances
                .iter()
                .enumerate()
                .filter(|(_, i)| i.workspace == ws && !i.receiving)
            {
                built.model.links.push((
                    BoxId::new(graph_ports::instance_key(p.id, r)),
                    BoxId::new(graph_ports::instance_key(p.id, n)),
                ));
            }
        }
        for (n, i) in p.instances.iter().enumerate() {
            if i.workspace != ws {
                continue;
            }
            let key = graph_ports::instance_key(p.id, n);
            // NG-189a: it goes along when its node is dragged.
            if let Some(node) = graph_port_attach::owner(p, i) {
                let carried = built.model.carries.entry(BoxId::new(node)).or_default();
                carried.push(BoxId::new(key.clone()));
            }
            let picked = selected.contains(&key);
            built
                .model
                .boxes
                .push(instance_box(ui, p, n, colour, picked, (vertical, bound)));
            let mut drawn: Vec<(String, PortRef, PortRef)> = vec![];
            let mut wire = |id: String, from: PortRef, to: PortRef| drawn.push((id, from, to));
            if i.receiving && source.is_some() && shown(&p.node) {
                wire(
                    key.clone(),
                    PortRef::new(&p.node, &p.channel, Side::Output),
                    PortRef::new(&key, IN_PORT, Side::Input),
                );
            }
            // An unbound instance feeds nothing: its inputs are back on
            // their own values (NG-69).
            for (k, f) in i.feeds.iter().enumerate().filter(|_| bound) {
                let Some((node, channel)) = split_feed(f) else {
                    continue;
                };
                // The direct wire is drawn through the instance instead.
                built.model.wires.retain(|w| {
                    !(w.from.node.0 == p.node
                        && w.from.port == p.channel
                        && w.to.node.0 == node
                        && w.to.port == channel)
                });
                if shown(node) {
                    wire(
                        format!("{key}>{k}"),
                        PortRef::new(&key, OUT_PORT, Side::Output),
                        PortRef::new(node, channel, Side::Input),
                    );
                }
            }
            for (id, from, to) in drawn {
                let key = super::schematic_elbows_ui::key_between(&from, &to);
                built.push_display_wire(Wire {
                    id,
                    from,
                    to,
                    colour,
                    selected: picked_wires.contains(&key),
                    dashed: false,
                    ignores_pointer: false,
                    elbows: vec![],
                    selected_elbow: None,
                });
            }
        }
    }
}

/// The keys (`schematic_elbows::wire_key`) of the port wires among canvas
/// wires `ids`.
pub(super) fn wire_keys(built: &super::schematic_canvas::RigModel, ids: &[String]) -> Vec<String> {
    let port = |r: &PortRef| graph_ports::parse_key(&r.node.0).is_some();
    built
        .model
        .wires
        .iter()
        .filter(|w| (port(&w.from) || port(&w.to)) && ids.contains(&w.id))
        .map(|w| super::schematic_elbows_ui::key_of(built, w))
        .collect()
}

/// What a port wire's key stands for: its port and instance, and the input
/// fed (`node|channel`) when it's a giving one.
fn wire_of(key: &str) -> Option<(u64, usize, Option<String>)> {
    let (from, _, to, to_port) = schematic_elbows::parse_wire_key(key)?;
    if let Some((id, n)) = graph_ports::parse_key(to) {
        return Some((id, n, None));
    }
    let (id, n) = graph_ports::parse_key(from)?;
    Some((id, n, Some(graph_ports::feed(to, to_port))))
}

/// How an instance's ring and name are drawn (NG-127c).
#[derive(Clone, Copy, Debug)]
pub(super) struct RingLook {
    pub(super) global: bool,
    pub(super) receiving: bool,
    /// Its port is under the pointer.
    pub(super) lit: bool,
    pub(super) bound: bool,
}

/// Which instance boxes get a ring, and how, by box key.
pub(super) fn rings(
    scene: &operandi_core::Scene,
    model: &operandi_core::rig_schematic::Schematic,
    hovered: Option<u64>,
) -> BTreeMap<String, RingLook> {
    let mut out = BTreeMap::new();
    for p in graph_ports::ports(scene) {
        let bound = p.is_bound(model);
        for (n, i) in p.instances.iter().enumerate() {
            let look = RingLook {
                global: p.global,
                receiving: i.receiving,
                lit: hovered == Some(p.id),
                bound,
            };
            out.insert(graph_ports::instance_key(p.id, n), look);
        }
    }
    out
}

/// An instance's dashed ring and name (NG-127c), drawn with its box so
/// they follow a drag. The ring sits round the dot; the name beside it in
/// a horizontal flow (centred on the dot), under it for a receiving
/// instance and over it for a giving one in a vertical flow. A global
/// port's ring is wider.
pub(super) fn paint_ring(f: &BoxFrame, ring: RingLook, vertical: bool) {
    let RingLook {
        global,
        receiving,
        lit,
        bound,
    } = ring;
    let zoom = f.transform.zoom;
    let r = f.rect;
    let off = (RING_RADIUS + RING_GLOBAL + LABEL_GAP) * zoom;
    let (centre, label, align) = match (vertical, receiving) {
        (false, true) => (
            r.left_center(),
            pos2(r.left() + off, r.center().y),
            Align2::LEFT_CENTER,
        ),
        (false, false) => (
            r.right_center(),
            pos2(r.right() - off, r.center().y),
            Align2::RIGHT_CENTER,
        ),
        (true, true) => (
            r.center_top(),
            pos2(r.center().x, r.top() + off),
            Align2::CENTER_TOP,
        ),
        (true, false) => (
            r.center_bottom(),
            pos2(r.center().x, r.bottom() - off),
            Align2::CENTER_BOTTOM,
        ),
    };
    let radius = ring_radius(global) * zoom;
    let step = (RING_DASH + RING_GAP) * zoom;
    let dashes = (std::f32::consts::TAU * radius / step).floor().max(4.) as usize;
    let slice = std::f32::consts::TAU / dashes as f32;
    let dash = slice * RING_DASH / (RING_DASH + RING_GAP);
    let accent = crate::theme::orange();
    let text = if lit { accent } else { f.canvas_box.look.text };
    let colour = if lit {
        accent
    } else {
        text.gamma_multiply(if bound { 0.7 } else { 0.4 })
    };
    for d in 0..dashes {
        let a = d as f32 * slice;
        let at = |a: f32| centre + radius * vec2(a.cos(), a.sin());
        f.painter
            .line_segment([at(a), at(a + dash)], Stroke::new(RING_STROKE, colour));
    }
    f.painter.text(
        label,
        align,
        &f.canvas_box.title,
        FontId::proportional(LABEL_SIZE * zoom),
        text,
    );
}

/// The line mapping a channel dragged out of the "+" menu as an output
/// when it isn't on the node yet.
fn map_first(view: &PageView, from: &PortRef) -> Vec<String> {
    let shown = view
        .schematic
        .nodes
        .iter()
        .any(|n| n.key == from.node.0 && composed_ports::lists(&n.outputs, &from.port));
    if shown {
        return vec![];
    }
    vec![format!(
        "operandi.graph.map node:{} channel:{{{}}} as:output",
        from.node.0, from.port
    )]
}

impl Operandi {
    /// Another instance of port `id`, feeding nothing yet, at `at`.
    pub(super) fn schematic_port_another_lines(
        &mut self,
        page: PageId,
        view: &PageView,
        id: u64,
        at: [f32; 2],
    ) -> Vec<String> {
        let mut out = vec![];
        let line = format!(
            "operandi.graph.ngPortPlace port:{id} workspace:{{ws}} at:{}/{}",
            at[0], at[1]
        );
        self.schematic_on_page(page, view, line, &mut out);
        out
    }

    /// Create: the port, with its source mapped as an output first when
    /// it came from the "+" menu and isn't on the node yet. One undo step.
    pub(super) fn schematic_port_create_lines(
        &mut self,
        page: PageId,
        view: &PageView,
        draft: &PortDraft,
    ) -> Vec<String> {
        let line = format!(
            "operandi.graph.ngPortAdd workspace:{{ws}} node:{} channel:{{{}}} name:{{{}}} scope:{} at:{}/{}",
            draft.from.node.0,
            draft.from.port,
            draft.name.trim(),
            if draft.global { "global" } else { "local" },
            draft.at[0],
            draft.at[1],
        );
        let mut out = map_first(view, &draft.from);
        self.schematic_on_page(page, view, line, &mut out);
        super::schematic_select::folded("New Nodegraph Port", out)
    }

    /// Bind: the unbound port takes this output as its source, with its
    /// receiving instance at the drop, and the source is wired again to
    /// every input its giving instances fed (NG-67, NG-69). One undo step.
    pub(super) fn schematic_port_bind_lines(
        &mut self,
        page: PageId,
        view: &PageView,
        id: u64,
        draft: &PortDraft,
    ) -> Vec<String> {
        let Some(p) = graph_ports::ports(&self.editor.scene)
            .iter()
            .find(|p| p.id == id)
        else {
            return vec![];
        };
        let (node, channel) = (&draft.from.node.0, &draft.from.port);
        let feeds: Vec<String> = p
            .instances
            .iter()
            .flat_map(|i| i.feeds.iter().cloned())
            .collect();
        let mut out = map_first(view, &draft.from);
        let line = format!(
            "operandi.graph.ngPortBind port:{id} workspace:{{ws}} node:{node} channel:{{{channel}}} at:{}/{}",
            draft.at[0], draft.at[1]
        );
        self.schematic_on_page(page, view, line, &mut out);
        for f in &feeds {
            let Some((to, port)) = split_feed(f) else {
                continue;
            };
            match super::schematic_ui::connect_line(&view.schematic, node, channel, to, port) {
                Ok(line) => out.push(line),
                Err(e) => self.status = e,
            }
        }
        super::schematic_select::folded("Bind Nodegraph Port", out)
    }

    /// The lines that move port instances; the other places are left in
    /// `places` for the page.
    pub(super) fn schematic_port_moves(
        page: PageId,
        places: &mut Vec<(String, [f32; 2])>,
        lines: &mut Vec<String>,
    ) {
        if !matches!(page, PageId::Saved(_)) {
            return;
        }
        places.retain(|(key, at)| {
            let Some((id, n)) = graph_ports::parse_key(key) else {
                return true;
            };
            lines.push(format!(
                "operandi.graph.ngPortMove port:{id} instance:{n} at:{}/{}",
                at[0].round(),
                at[1].round()
            ));
            false
        });
    }

    /// The lines that feed `to` from port `id`: the rig wire from the
    /// port's source (NG-67), then a new giving instance at `at`, or one
    /// more input for `instance`. One undo step.
    pub(super) fn schematic_port_feed_lines(
        &mut self,
        page: PageId,
        view: &PageView,
        id: u64,
        instance: Option<usize>,
        to: &PortRef,
        at: [f32; 2],
    ) -> Vec<String> {
        let Some(p) = graph_ports::ports(&self.editor.scene)
            .iter()
            .find(|p| p.id == id)
        else {
            return vec![];
        };
        let (node, channel) = (p.node.clone(), p.channel.clone());
        let mut out = vec![];
        // An unbound port only records the input, wired when it is bound
        // again (NG-69).
        if p.is_bound(&view.schematic) {
            match super::schematic_ui::connect_line(
                &view.schematic,
                &node,
                &channel,
                &to.node.0,
                &to.port,
            ) {
                Ok(line) => out.push(line),
                Err(e) => {
                    self.status = e;
                    return vec![];
                }
            }
        }
        let feeds = graph_ports::feed(&to.node.0, &to.port);
        match instance {
            Some(n) => out.push(format!(
                "operandi.graph.ngPortFeed port:{id} instance:{n} feeds:{{{feeds}}}"
            )),
            None => self.schematic_on_page(
                page,
                view,
                format!(
                    "operandi.graph.ngPortPlace port:{id} workspace:{{ws}} at:{}/{} feeds:{{{feeds}}}",
                    at[0], at[1]
                ),
                &mut out,
            ),
        }
        super::schematic_select::folded("Use Nodegraph Port", out)
    }

    /// A wire from a giving instance let go on an input: one more input
    /// fed from that instance (NG-189). True when `from` is an instance.
    pub(super) fn schematic_port_dropped(
        &mut self,
        page: PageId,
        view: &PageView,
        from: &PortRef,
        to: &PortRef,
        pointer: Option<Pos2>,
        lines: &mut Vec<String>,
    ) -> bool {
        let Some((id, n)) = graph_ports::parse_key(&from.node.0) else {
            return false;
        };
        // On a "+" its menu picks the input (NG-178), as for the wire of
        // what the port carries.
        if to.port == ADD {
            let ports = graph_ports::ports(&self.editor.scene).iter();
            let Some(source) = ports
                .filter(|p| p.id == id)
                .map(|p| (p.node.clone(), p.channel.clone()))
                .next()
            else {
                return true;
            };
            let (node, channel) = (&source.0, &source.1);
            let model = &view.schematic;
            self.schematic_drop(model, node, channel, &to.node.0, ADD, pointer, lines);
            let any = PortRef::new(&to.node.0, "{}", to.side);
            let feed = self.schematic_port_feed_lines(page, view, id, Some(n), &any, [0., 0.]);
            if let Some(pick) = &mut self.schematic.pick {
                pick.port_lines = feed;
            }
            return true;
        }
        let out = self.schematic_port_feed_lines(page, view, id, Some(n), to, [0., 0.]);
        lines.extend(out);
        true
    }

    /// The lines removing port wires `keys` (NG-130c), with the instances
    /// `nodes` deleted too: a receiving wire unbinds its port, as its
    /// instance does (NG-69); a giving one stops feeding its input, with
    /// the rig wire it stands for and its elbows.
    pub(super) fn schematic_port_wire_lines(
        &self,
        page: PageId,
        view: &PageView,
        keys: &[String],
        nodes: &[String],
    ) -> Vec<String> {
        let scene = &self.editor.scene;
        let mut gone = nodes.to_vec();
        let wires: Vec<_> = keys.iter().filter_map(|k| Some((k, wire_of(k)?))).collect();
        for (_, (id, n, _)) in wires.iter().filter(|(_, w)| w.2.is_none()) {
            gone.push(graph_ports::instance_key(*id, *n));
        }
        let ports = graph_ports::ports(scene);
        let instances: Vec<(u64, usize)> = gone
            .iter()
            .filter_map(|k| graph_ports::parse_key(k))
            .collect();
        let mut out = vec![];
        for (key, (id, n, feed)) in &wires {
            let (Some(feed), Some(p)) = (feed, ports.iter().find(|p| p.id == *id)) else {
                continue;
            };
            // Its instance deleted takes the wire with it.
            if instances.contains(&(*id, *n)) {
                continue;
            }
            // Unbinding the port already unwires every input it fed.
            let unbound = instances
                .iter()
                .any(|(i, m)| i == id && p.instances.get(*m).is_some_and(|i| i.receiving));
            if !unbound {
                out.extend(unwire(view, p, feed));
            }
            out.push(format!(
                "operandi.graph.ngPortUnfeed port:{id} instance:{n} feeds:{{{feed}}}"
            ));
            if let PageId::Saved(ws) = page
                && !schematic_elbows::elbows(scene, ws, key).is_empty()
            {
                out.push(schematic_elbows::elbows_line(ws, key, &[]));
            }
        }
        out.extend(self.schematic_port_delete_lines(view, &gone));
        out
    }

    /// Delete on selected instances: a giving one goes with the wires it
    /// stands for; the receiving one leaves the port unbound, its giving
    /// instances in place and the source's wires to their inputs removed
    /// (NG-69).
    fn schematic_port_delete_lines(&self, view: &PageView, keys: &[String]) -> Vec<String> {
        let mut picked: Vec<(u64, usize)> = keys
            .iter()
            .filter_map(|k| graph_ports::parse_key(k))
            .collect();
        // Highest instance first, so the indices still hold.
        picked.sort_by(|a, b| b.cmp(a));
        picked.dedup();
        let mut out = vec![];
        for p in graph_ports::ports(&self.editor.scene) {
            let mine: Vec<usize> = picked
                .iter()
                .filter(|(id, _)| *id == p.id)
                .map(|(_, n)| *n)
                .collect();
            let unbinds = mine
                .iter()
                .any(|n| p.instances.get(*n).is_some_and(|i| i.receiving));
            for (n, i) in p.instances.iter().enumerate() {
                if unbinds || mine.contains(&n) {
                    out.extend(i.feeds.iter().filter_map(|f| unwire(view, p, f)));
                }
            }
            for n in &mine {
                if p.instances.get(*n).is_some_and(|i| !i.receiving) {
                    out.push(format!(
                        "operandi.graph.ngPortUnplace port:{} instance:{n}",
                        p.id
                    ));
                }
            }
            if unbinds {
                out.push(format!("operandi.graph.ngPortUnbind port:{}", p.id));
            }
        }
        out
    }

    /// *Delete port*: the port, all its instances and the wires they stood
    /// for, in one undo step (NG-69).
    fn schematic_port_remove_lines(&self, view: &PageView, id: u64) -> Vec<String> {
        let Some(p) = graph_ports::ports(&self.editor.scene)
            .iter()
            .find(|p| p.id == id)
        else {
            return vec![];
        };
        let mut out: Vec<String> = p
            .instances
            .iter()
            .flat_map(|i| i.feeds.iter())
            .filter_map(|f| unwire(view, p, f))
            .collect();
        out.push(format!("operandi.graph.ngPortRemove port:{id}"));
        super::schematic_select::folded("Delete Nodegraph Port", out)
    }

    /// A selected instance's port, in a box at the canvas's top right
    /// (NG-189): its name and scope to edit, its type, source, instances
    /// and inputs fed, and *Delete port*.
    pub(super) fn schematic_port_properties(
        &mut self,
        ui: &mut Ui,
        canvas: Rect,
        view: &PageView,
        lines: &mut Vec<String>,
    ) {
        let mut keys = self
            .schematic
            .selected_nodes
            .iter()
            .filter_map(|k| graph_ports::parse_key(k));
        let (Some((id, _)), None) = (keys.next(), keys.next()) else {
            self.schematic.port_name = None;
            return;
        };
        let scene = &self.editor.scene;
        let Some(p) = graph_ports::ports(scene).iter().find(|p| p.id == id) else {
            return;
        };
        let facts = port_facts(scene, view, p);
        let (name, global) = (p.name.clone(), p.global);
        if self
            .schematic
            .port_name
            .as_ref()
            .is_none_or(|(i, _)| *i != id)
        {
            self.schematic.port_name = Some((id, name.clone()));
        }
        let area = Rect::from_min_size(
            pos2(
                canvas.right() - PROPS_W - PROPS_MARGIN,
                canvas.top() + PROPS_MARGIN,
            ),
            vec2(PROPS_W, canvas.height() - 2. * PROPS_MARGIN),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let mut out = vec![];
        let mut remove = false;
        super::schematic_menu_list::menu_frame(&child).show(&mut child, |ui| {
            ui.set_width(PROPS_W - 2. * super::schematic_menu_list::MENU_MARGIN);
            ui.strong("Nodegraph port");
            let typed = &mut self.schematic.port_name.as_mut().expect("set above").1;
            let field =
                ui.add(crate::controls::field_edit::singleline(typed).desired_width(f32::INFINITY));
            crate::controls::numeric_tab::register(ui, &field, Some(typed));
            let done = field.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            let trimmed = typed.trim().to_owned();
            if done && !trimmed.is_empty() && trimmed != name {
                out.push(format!(
                    "operandi.graph.ngPortSet port:{id} name:{{{trimmed}}}"
                ));
            }
            let mut g = global;
            ui.horizontal(|ui| {
                ui.radio_value(&mut g, false, "Local")
                    .on_hover_text("Usable on this level only");
                ui.radio_value(&mut g, true, "Global")
                    .on_hover_text("Also usable inside the groups on this level");
            });
            if g != global {
                let scope = if g { "global" } else { "local" };
                out.push(format!("operandi.graph.ngPortSet port:{id} scope:{scope}"));
            }
            for line in &facts {
                ui.label(line);
            }
            remove = ui.button("Delete port").clicked();
        });
        if remove {
            out = self.schematic_port_remove_lines(view, id);
            self.schematic.selected_nodes.clear();
        }
        lines.extend(out);
    }
}

/// The port's type, source, instances and inputs fed, one line each, for
/// its tooltip and properties (NG-127c, NG-189).
fn port_facts(scene: &operandi_core::Scene, view: &PageView, p: &GraphPort) -> Vec<String> {
    let model = &view.schematic;
    let source = model
        .nodes
        .iter()
        .find(|n| p.is_bound(model) && n.key == p.node);
    let (kind, from) = match source {
        Some(n) => {
            let look = super::schematic_display::NodeLook {
                scene,
                compact: false,
                expanded: None,
                metrics: &Default::default(),
                vertical: false,
            };
            (
                look.port_type(n, &p.channel, true).name().to_owned(),
                format!("\u{2190} {} \u{b7} {}", n.label, p.channel),
            )
        }
        None => ("\u{2014}".to_owned(), "Unbound".to_owned()),
    };
    let fed: usize = p.instances.iter().map(|i| i.feeds.len()).sum();
    vec![
        format!("Type: {kind}"),
        format!("Source: {from}"),
        format!("Instances: {}", p.instances.len()),
        format!("Inputs fed: {fed}"),
    ]
}

/// The tooltip of a hovered instance (NG-127c): name, type, scope,
/// source and inputs fed.
pub(super) fn port_tip(scene: &operandi_core::Scene, view: &PageView, key: &str) -> Option<String> {
    let (id, _) = graph_ports::parse_key(key)?;
    let p = graph_ports::ports(scene).iter().find(|p| p.id == id)?;
    let scope = if p.global { "Global" } else { "Local" };
    let mut tip = format!("{}\n{scope}", p.name);
    for line in port_facts(scene, view, p) {
        tip.push('\n');
        tip.push_str(&line);
    }
    Some(tip)
}

/// The line removing the rig wire from the source to the fed input `f`.
fn unwire(view: &PageView, p: &GraphPort, f: &str) -> Option<String> {
    let (node, channel) = (p.node.as_str(), p.channel.as_str());
    let (to, port) = split_feed(f)?;
    let w =
        view.schematic.wires.iter().find(|w| {
            w.from == node && w.from_port == channel && w.to == to && w.to_port == port
        })?;
    let port = if w.from.starts_with("piece:") {
        "out".to_owned()
    } else {
        w.to_port.clone()
    };
    Some(format!(
        "operandi.rig.unwire piece:{} port:{{{port}}}",
        w.piece
    ))
}
