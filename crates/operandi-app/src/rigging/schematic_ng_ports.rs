//! Nodegraph ports in the rig Schematic (node graph plan 1.4, #1386;
//! NG-64..66, NG-127c, NG-188). A wire from an output dropped on empty
//! background asks for the new port's name and scope (local or global;
//! Sylvain, 2026-12-15); Create makes the port with its receiving instance
//! where the wire was dropped, in one undo step.
//!
//! An instance is drawn as a small box with the port's name, its dot
//! wired from the source output and ringed with a dashed circle (NG-127c);
//! a global port's ring is wider. It moves like a node and Delete removes
//! the port.

use crate::controls::unavailable::Gate;
use crate::node_canvas::canvas::BoxFrame;
use crate::node_canvas::model::{
    BoxId, BoxLook, CanvasBox, Display, Port, PortDrag, PortRef, Side, Wire,
};
use crate::node_canvas::view::Transform;
use crate::*;
use operandi_core::rigging::graph_ports::{self, GraphPort};
use operandi_core::schematic_pages::{PageId, PageView};
use std::collections::BTreeMap;

/// A port being named, before Create.
#[derive(Clone, Debug)]
pub(crate) struct PortDraft {
    /// The output it is made from.
    pub(crate) from: PortRef,
    /// Where the wire was dropped, on the page and on screen.
    pub(crate) at: [f32; 2],
    pub(crate) screen: Pos2,
    pub(crate) name: String,
    pub(crate) global: bool,
}

/// An input looking for a nodegraph port to use (NG-189): the list of
/// ports, opened where its wire was let go.
#[derive(Clone, Debug)]
pub(crate) struct PortChoice {
    /// The input to feed.
    pub(crate) to: PortRef,
    pub(crate) at: [f32; 2],
    pub(crate) screen: Pos2,
    pub(crate) search: String,
}

/// The instance's port name on its box: a receiving one's input, a
/// giving one's output.
const IN_PORT: &str = "in";
const OUT_PORT: &str = "out";
/// The instance's height in a horizontal flow, in page units.
const BOX_H: f32 = 20.;
/// The name's text size, and the room between the ring and the name, in
/// page units.
const LABEL_SIZE: f32 = 12.;
const LABEL_GAP: f32 = 4.;
/// Average width of a name character, in page units, to size the pin.
const CHAR_W: f32 = 7.;
/// The dashed ring around the instance's dot: radius, dash and gap, in
/// page units, and how much wider a global port's ring is (NG-127c).
const RING_RADIUS: f32 = 8.;
const RING_DASH: f32 = 2.5;
const RING_GAP: f32 = 2.;
const RING_GLOBAL: f32 = 2.5;
const RING_STROKE: f32 = 1.2;
/// The dialog's width, in points.
const DIALOG_W: f32 = 180.;

/// One instance's box: a receiving one takes the source on its left, a
/// giving one feeds inputs from its right (NG-65, NG-127c).
fn instance_box(
    ui: &Ui,
    p: &GraphPort,
    n: usize,
    colour: Color32,
    selected: bool,
    vertical: bool,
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
        id: BoxId::new(graph_ports::instance_key(p.id, n)),
        rect: [i.x, i.y, w, h],
        ports: vec![Port {
            shape: Default::default(),
            name: name.to_owned(),
            side,
            y: h / 2.,
            label: None,
            label_colour: None,
            colour,
            drag,
            drops_ignored: true,
            removable: false,
            declared: true,
            button: false,
        }],
        hidden: false,
        title: p.name.clone(),
        header_h: h,
        look: BoxLook {
            strip: None,
            fill: visuals.extreme_bg_color,
            header: None,
            outline: visuals.widgets.noninteractive.bg_stroke.color,
            text: visuals.text_color(),
            locked: false,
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

/// A pin's page size: the ring beside its name in a horizontal flow, above
/// or below it in a vertical one, so the name never crosses the ring.
fn pin_size(name: &str, vertical: bool) -> [f32; 2] {
    let text = CHAR_W * name.chars().count() as f32;
    let ring = RING_RADIUS + RING_GLOBAL;
    if vertical {
        [text.max(2. * ring), ring + LABEL_GAP + LABEL_SIZE]
    } else {
        [ring + LABEL_GAP + text, BOX_H]
    }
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
    selected: &std::collections::BTreeSet<String>,
    (vertical, links): (bool, bool),
    built: &mut super::schematic_canvas::RigModel,
) {
    let PageId::Saved(ws) = page else {
        return;
    };
    let shown = |k: &str| view.positions.contains_key(k);
    for p in graph_ports::ports(look.scene) {
        let source = view.schematic.nodes.iter().find(|n| n.key == p.node);
        let colour = source.map_or(ui.visuals().weak_text_color(), |n| {
            crate::node_canvas::port_looks::wire_colour(&look.port_type(n, &p.channel, true))
        });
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
            let picked = selected.contains(&key);
            built
                .model
                .boxes
                .push(instance_box(ui, p, n, colour, picked, vertical));
            let mut drawn: Vec<(String, PortRef, PortRef)> = vec![];
            let mut wire = |id: String, from: PortRef, to: PortRef| drawn.push((id, from, to));
            if i.receiving && source.is_some() && shown(&p.node) {
                wire(
                    key.clone(),
                    PortRef::new(&p.node, &p.channel, Side::Output),
                    PortRef::new(&key, IN_PORT, Side::Input),
                );
            }
            for (k, f) in i.feeds.iter().enumerate() {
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
                built.push_display_wire(Wire {
                    id,
                    from,
                    to,
                    colour,
                    selected: false,
                    ignores_pointer: true,
                });
            }
        }
    }
}

/// Which instance boxes get a ring: (global, receiving) by box key.
pub(super) fn rings(scene: &operandi_core::Scene) -> BTreeMap<String, (bool, bool)> {
    let mut out = BTreeMap::new();
    for p in graph_ports::ports(scene) {
        for (n, i) in p.instances.iter().enumerate() {
            out.insert(graph_ports::instance_key(p.id, n), (p.global, i.receiving));
        }
    }
    out
}

/// An instance's dashed ring and name (NG-127c), drawn with its box so
/// they follow a drag. The ring sits round the dot; the name beside it in
/// a horizontal flow (centred on the dot), under it for a receiving
/// instance and over it for a giving one in a vertical flow. A global
/// port's ring is wider.
pub(super) fn paint_ring(f: &BoxFrame, global: bool, receiving: bool, vertical: bool) {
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
    let text = f.canvas_box.look.text;
    let colour = text.gamma_multiply(0.7);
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

impl Operandi {
    /// A wire from an output let go on empty background: ask for the new
    /// port's name and scope (NG-188).
    pub(super) fn schematic_port_draft(&mut self, from: &PortRef, screen: Pos2, t: Transform) {
        if from.side != Side::Output {
            return;
        }
        let at = t.to_page(screen);
        let name = graph_ports::default_name(&self.editor.scene, &from.node.0, &from.port);
        self.schematic.port_draft = Some(PortDraft {
            from: from.clone(),
            at: [at.x.round(), (at.y - BOX_H / 2.).round()],
            screen,
            name,
            global: false,
        });
    }

    /// The new port's dialog: name, Local or Global, Create or Cancel.
    /// Enter creates, Esc cancels.
    pub(super) fn schematic_port_dialog(
        &mut self,
        ui: &Ui,
        view: &PageView,
        page: Option<PageId>,
        lines: &mut Vec<String>,
    ) {
        let (Some(mut draft), Some(page)) = (self.schematic.port_draft.take(), page) else {
            return;
        };
        let (mut create, mut close) = (false, false);
        egui::Area::new(egui::Id::new("schematic-ng-port"))
            .fixed_pos(draft.screen)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                super::schematic_menu_list::menu_frame(ui).show(ui, |ui| {
                    ui.set_width(DIALOG_W);
                    ui.strong("New nodegraph port");
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut draft.name)
                            .hint_text("Name")
                            .desired_width(f32::INFINITY),
                    );
                    crate::controls::numeric_tab::register(ui, &field, Some(&draft.name));
                    field.request_focus();
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut draft.global, false, "Local")
                            .on_hover_text("Usable on this level only");
                        ui.radio_value(&mut draft.global, true, "Global")
                            .on_hover_text("Also usable inside the groups on this level");
                    });
                    let empty = draft.name.trim().is_empty();
                    ui.horizontal(|ui| {
                        let ok = ui.gated(
                            empty.then_some("Give the port a name"),
                            egui::Button::new("Create"),
                        );
                        create = ok.clicked();
                        close = ui.button("Cancel").clicked();
                    });
                    let (enter, esc) = ui.input(|i| {
                        (
                            i.key_pressed(egui::Key::Enter),
                            i.key_pressed(egui::Key::Escape),
                        )
                    });
                    create |= enter && !empty;
                    close |= esc;
                });
            });
        if create {
            let line = format!(
                "operandi.graph.ngPortAdd workspace:{{ws}} node:{} channel:{{{}}} name:{{{}}} scope:{} at:{}/{}",
                draft.from.node.0,
                draft.from.port,
                draft.name.trim(),
                if draft.global { "global" } else { "local" },
                draft.at[0],
                draft.at[1],
            );
            // A channel dragged out of the "+" menu may not be on the
            // node yet: map it as an output first, in the same undo step.
            let shown = view
                .schematic
                .nodes
                .iter()
                .any(|n| n.key == draft.from.node.0 && n.outputs.contains(&draft.from.port));
            let mut out = vec![];
            if !shown {
                out.push(format!(
                    "operandi.graph.map node:{} channel:{{{}}} as:output",
                    draft.from.node.0, draft.from.port
                ));
            }
            self.schematic_on_page(page, view, line, &mut out);
            lines.extend(super::schematic_select::folded("New Nodegraph Port", out));
        } else if !close {
            self.schematic.port_draft = Some(draft);
        }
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

    /// An input's wire let go on empty background: list the ports it can
    /// use (NG-173, NG-189).
    pub(super) fn schematic_port_choice_open(&mut self, to: &PortRef, screen: Pos2, t: Transform) {
        if to.side != Side::Input || graph_ports::ports(&self.editor.scene).is_empty() {
            return;
        }
        let at = t.to_page(screen);
        self.schematic.port_choice = Some(PortChoice {
            to: to.clone(),
            at: [at.x.round(), (at.y - BOX_H / 2.).round()],
            screen,
            search: String::new(),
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
        let link = match super::schematic_ui::connect_line(
            &view.schematic,
            &node,
            &channel,
            &to.node.0,
            &to.port,
        ) {
            Ok(line) => line,
            Err(e) => {
                self.status = e;
                return vec![];
            }
        };
        let feeds = graph_ports::feed(&to.node.0, &to.port);
        let mut out = vec![link];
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

    /// The list of ports for an input: search, then the ports by name,
    /// greyed with the reason when they can't feed it. Picking one places
    /// a giving instance where the wire was let go.
    pub(super) fn schematic_port_choice(
        &mut self,
        ui: &Ui,
        view: &PageView,
        page: Option<PageId>,
        lines: &mut Vec<String>,
    ) {
        use super::schematic_channel_pick::PickRow;
        use super::schematic_menu_list::{MENU_W, RowLook, menu_frame, menu_row, scrolled_rows};
        let (Some(mut choice), Some(page)) = (self.schematic.port_choice.take(), page) else {
            return;
        };
        let needle = choice.search.to_lowercase();
        let rows: Vec<(u64, PickRow, Color32)> = graph_ports::ports(&self.editor.scene)
            .iter()
            .filter(|p| p.name.to_lowercase().contains(&needle))
            .map(|p| {
                let refused = (p.node == choice.to.node.0)
                    .then(|| "It comes from this node: it would read itself back".to_owned());
                let colour = view
                    .schematic
                    .nodes
                    .iter()
                    .find(|n| n.key == p.node)
                    .map_or(ui.visuals().weak_text_color(), |n| {
                        let look = super::schematic_display::NodeLook {
                            scene: &self.editor.scene,
                            compact: false,
                            expanded: None,
                            metrics: &Default::default(),
                        };
                        crate::node_canvas::port_looks::wire_colour(
                            &look.port_type(n, &p.channel, true),
                        )
                    });
                (
                    p.id,
                    PickRow {
                        name: p.name.clone(),
                        refused,
                    },
                    colour,
                )
            })
            .collect();
        let pointer = ui.input(|i| i.pointer.latest_pos());
        let mut chosen = None;
        let shown = egui::Area::new(egui::Id::new("schematic-ng-port-choice"))
            .fixed_pos(choice.screen)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                menu_frame(ui).show(ui, |ui| {
                    ui.set_width(MENU_W);
                    let field = ui.add(
                        egui::TextEdit::singleline(&mut choice.search)
                            .hint_text("Search ports")
                            .frame(false)
                            .desired_width(f32::INFINITY),
                    );
                    crate::controls::numeric_tab::register(ui, &field, Some(&choice.search));
                    field.request_focus();
                    ui.separator();
                    if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        chosen = rows.iter().find(|r| r.1.refused.is_none()).map(|r| r.0);
                    }
                    scrolled_rows(ui, rows.len(), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        if rows.is_empty() {
                            ui.weak("No nodegraph ports");
                        }
                        for (id, row, colour) in &rows {
                            let look = RowLook {
                                input: false,
                                held: false,
                                pointer,
                                dot: Some(*colour),
                            };
                            if menu_row(ui, row, &look).clicked {
                                chosen = Some(*id);
                            }
                        }
                    });
                });
            });
        let menu = shown.response.rect;
        if let Some(id) = chosen {
            let out = self.schematic_port_feed_lines(page, view, id, None, &choice.to, choice.at);
            lines.extend(out);
            return;
        }
        let cancel = ui.input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.any_pressed()
                    && i.pointer.press_origin().is_some_and(|p| !menu.contains(p)))
        });
        if !cancel {
            self.schematic.port_choice = Some(choice);
        }
    }

    /// A wire from a giving instance let go on an input: one more input
    /// fed from that instance (NG-189). True when `from` is an instance.
    pub(super) fn schematic_port_dropped(
        &mut self,
        page: PageId,
        view: &PageView,
        from: &PortRef,
        to: &PortRef,
        lines: &mut Vec<String>,
    ) -> bool {
        let Some((id, n)) = graph_ports::parse_key(&from.node.0) else {
            return false;
        };
        let out = self.schematic_port_feed_lines(page, view, id, Some(n), to, [0., 0.]);
        lines.extend(out);
        true
    }

    /// Delete on selected instances: a giving one goes with the wires it
    /// stands for; the receiving one deletes the port, all its instances
    /// and their wires (NG-69).
    pub(super) fn schematic_port_delete_lines(
        &self,
        view: &PageView,
        keys: &[String],
    ) -> Vec<String> {
        let scene = &self.editor.scene;
        let mut picked: Vec<(u64, usize)> = keys
            .iter()
            .filter_map(|k| graph_ports::parse_key(k))
            .collect();
        // Highest instance first, so the indices still hold.
        picked.sort_by(|a, b| b.cmp(a));
        let removed: Vec<u64> = picked
            .iter()
            .filter(|(id, n)| {
                graph_ports::ports(scene)
                    .iter()
                    .any(|p| p.id == *id && p.instances.get(*n).is_some_and(|i| i.receiving))
            })
            .map(|(id, _)| *id)
            .collect();
        let mut out = vec![];
        for p in graph_ports::ports(scene) {
            for (n, i) in p.instances.iter().enumerate() {
                let gone = removed.contains(&p.id) || picked.contains(&(p.id, n));
                if !gone {
                    continue;
                }
                for f in &i.feeds {
                    if let Some(line) = unwire(view, &p.node, &p.channel, f) {
                        out.push(line);
                    }
                }
            }
        }
        for (id, n) in &picked {
            if !removed.contains(id) {
                out.push(format!(
                    "operandi.graph.ngPortUnplace port:{id} instance:{n}"
                ));
            }
        }
        let mut ports = removed;
        ports.dedup();
        out.extend(
            ports
                .iter()
                .map(|id| format!("operandi.graph.ngPortRemove port:{id}")),
        );
        out
    }
}

/// The line removing the rig wire from the source to the fed input `f`.
fn unwire(view: &PageView, node: &str, channel: &str, f: &str) -> Option<String> {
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
