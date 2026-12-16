//! A selected group's properties on the rig Schematic (node graph plan
//! 1.3, #1385; NG-53, NG-56, NG-217): its name, and each port with its
//! name, ▲ ▼ to reorder, ✕ to remove (with its wires, said in the canvas
//! note), and an own value for an input nothing outside is wired to.
//!
//! The box sits at the canvas's top right, like a nodegraph port's
//! (NG-189). Provisional: the spec puts rename, reorder and remove on the
//! port's right-click menu; rig groups have no Properties view yet. Own
//! values reach item channels only (a modifier's inputs keep their own).

use super::schematic_group_wire::{fed_outside, unwire};
use super::schematic_menu_list::{MENU_MARGIN, menu_frame};
use crate::controls::unavailable::Gate;
use crate::node_canvas::geometry::Hits;
use crate::*;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::rigging::graph_groups::{self, PortView, Ports};
use operandi_core::schematic_pages::PageView;

/// The box's width and its distance from the canvas's edges, in points
/// (as a nodegraph port's, NG-189).
const BOX_W: f32 = 200.;
const BOX_MARGIN: f32 = 8.;
/// A name field's width, in points.
const NAME_W: f32 = 120.;
/// The own value field's drag speed, per point.
const VALUE_SPEED: f64 = 0.01;

/// A group's name, or one of its ports', being typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Typing {
    pub group: u64,
    /// None: the group's own name; else the port's key.
    pub port: Option<String>,
    pub text: String,
}

/// A group port's name being typed in its bank, over the name (NG-127e).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BankTyping {
    pub group: u64,
    /// The port's key (`#<id>` or its source).
    pub port: String,
    pub text: String,
    /// Where the name is on screen.
    pub at: Rect,
}

/// The least width of the field typed over a bank name, in points.
const BANK_FIELD_MIN: f32 = 80.;

/// The command that names group `id`'s port `key`; an empty name goes
/// back to the name of what it's wired to.
fn port_rename_line(id: u64, key: &str, to: &str) -> String {
    format!("operandi.graph.groupPortSet group:{id} port:{{{key}}} name:{{{to}}}")
}

/// An item channel in a `node|channel` end.
fn item_channel(end: &str) -> Option<ChannelKey> {
    let (node, channel) = end.split_once('|')?;
    let id = node.strip_prefix("item:")?.parse().ok()?;
    Some(ChannelKey::new(id, channel))
}

/// The value an input port's members share (NG-56): Some(value), or None
/// when they differ ("mixed") or none is an item channel.
pub(super) fn shared_value(scene: &operandi_core::Scene, p: &PortView) -> (Option<f64>, bool) {
    let values: Vec<f64> = p
        .feeds
        .iter()
        .filter_map(|f| animation::read(scene, &item_channel(f)?))
        .collect();
    let first = values.first().copied();
    let mixed = values.iter().any(|v| Some(*v) != first);
    (first, mixed)
}

/// The rig lines removing every wire through port `p` of group `g`.
fn wires_through(
    scene: &operandi_core::Scene,
    view: &PageView,
    g: u64,
    p: &PortView,
) -> Vec<String> {
    let model = &view.schematic;
    match (&p.source, p.input) {
        (Some(s), true) => unwire(model, s, &p.feeds),
        (Some(s), false) => unwire(model, s, &fed_outside(scene, model, g, p)),
        (None, _) => vec![],
    }
}

impl Operandi {
    /// Shows the selected group's properties at the canvas's top right.
    pub(super) fn schematic_group_properties(
        &mut self,
        ui: &mut Ui,
        canvas: Rect,
        view: &PageView,
        lines: &mut Vec<String>,
    ) {
        let mut groups = self
            .schematic
            .selected_nodes
            .iter()
            .filter_map(|k| graph_groups::parse_key(k));
        let (Some(id), None) = (groups.next(), groups.next()) else {
            self.schematic.group_typing = None;
            return;
        };
        let scene = &self.editor.scene;
        let Some(group) = graph_groups::group(scene, id).cloned() else {
            return;
        };
        let ports = graph_groups::ports(scene, &view.schematic, id);
        let area = Rect::from_min_size(
            pos2(
                canvas.right() - BOX_W - BOX_MARGIN,
                canvas.top() + BOX_MARGIN,
            ),
            vec2(BOX_W, canvas.height() - 2. * BOX_MARGIN),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let mut out = vec![];
        menu_frame(&child).show(&mut child, |ui| {
            ui.set_width(BOX_W - 2. * MENU_MARGIN);
            ui.strong("Group");
            self.group_name_row(ui, id, None, &group.name, &mut out);
            self.group_port_rows(ui, view, id, &ports, &mut out);
        });
        lines.extend(out);
    }

    /// A name: shown as a button; clicked, a field whose Enter (or focus
    /// leaving) renames.
    fn group_name_row(
        &mut self,
        ui: &mut Ui,
        id: u64,
        port: Option<&PortView>,
        name: &str,
        out: &mut Vec<String>,
    ) {
        let key = port.map(|p| p.key.clone());
        let typing = self
            .schematic
            .group_typing
            .as_mut()
            .filter(|t| t.group == id && t.port == key);
        let Some(t) = typing else {
            if ui.button(name).on_hover_text("Rename").clicked() {
                self.schematic.group_typing = Some(Typing {
                    group: id,
                    port: key,
                    text: name.to_owned(),
                });
            }
            return;
        };
        let field = ui.add(egui::TextEdit::singleline(&mut t.text).desired_width(NAME_W));
        crate::controls::numeric_tab::register(ui, &field, Some(t.text.as_str()));
        field.request_focus();
        if field.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let to = t.text.trim().to_owned();
            // A port's name may be emptied: it then shows what it's wired
            // to again (NG-127e); a group always has a name.
            match port {
                None if !to.is_empty() && to != name => {
                    out.push(format!(
                        "operandi.graph.groupRename group:{id} name:{{{to}}}"
                    ));
                }
                Some(p) if to != name => out.push(port_rename_line(id, &p.key, &to)),
                _ => {}
            }
            self.schematic.group_typing = None;
        }
    }

    /// Each port: its name, an own value for an unwired input, ▲ ▼ ✕.
    fn group_port_rows(
        &mut self,
        ui: &mut Ui,
        view: &PageView,
        id: u64,
        ports: &Ports,
        out: &mut Vec<String>,
    ) {
        for (title, list) in [("Inputs", &ports.inputs), ("Outputs", &ports.outputs)] {
            ui.separator();
            ui.weak(title);
            for (k, p) in list.iter().enumerate() {
                ui.horizontal(|ui| {
                    let name = super::schematic_groups::port_label(p);
                    self.group_name_row(ui, id, Some(p), &name, out);
                    if p.input && p.source.is_none() && !p.feeds.is_empty() {
                        self.group_own_value(ui, p, out);
                    }
                    let set = |index: usize| {
                        format!(
                            "operandi.graph.groupPortSet group:{id} port:{{{}}} index:{index}",
                            p.key
                        )
                    };
                    let first = (k == 0).then_some("Already first");
                    if ui.gated(first, egui::Button::new("▲")).clicked() {
                        out.push(set(k - 1));
                    }
                    let last = (k + 1 == list.len()).then_some("Already last");
                    if ui.gated(last, egui::Button::new("▼")).clicked() {
                        out.push(set(k + 1));
                    }
                    if ui
                        .button("✕")
                        .on_hover_text("Remove the port and its wires")
                        .clicked()
                    {
                        self.group_port_remove(view, id, p, out);
                    }
                });
            }
        }
    }

    /// NG-56: the value the input gives the members it feeds; one undo
    /// step when the drag or typing ends (UIC-53).
    fn group_own_value(&mut self, ui: &mut Ui, p: &PortView, out: &mut Vec<String>) {
        let (value, mixed) = shared_value(&self.editor.scene, p);
        let Some(value) = value else {
            return;
        };
        let mut v = self.schematic.group_value.unwrap_or(value);
        let r = ui.add(egui::DragValue::new(&mut v).speed(VALUE_SPEED));
        let r = if mixed {
            r.on_hover_text("Mixed: the members differ")
        } else {
            r
        };
        if r.changed() {
            self.schematic.group_value = Some(v);
        }
        let done = r.drag_stopped() || (r.lost_focus() && !r.dragged());
        if let (true, Some(v)) = (done, self.schematic.group_value.take()) {
            let keys: Vec<String> = p
                .feeds
                .iter()
                .filter_map(|f| item_channel(f))
                .map(|k| k.text())
                .collect();
            if !keys.is_empty() {
                let values = vec![v.to_string(); keys.len()].join(",");
                out.push(format!(
                    "operandi.channel.setValues channels:{} values:{values}",
                    keys.join(",")
                ));
            }
        }
    }

    /// ✕: the port's wires go, then a kept port itself, in one step; the
    /// canvas note says how many wires went (NG-217).
    fn group_port_remove(&mut self, view: &PageView, id: u64, p: &PortView, out: &mut Vec<String>) {
        let mut step = wires_through(&self.editor.scene, view, id, p);
        let wires = step.len();
        if p.kept.is_some() {
            step.push(format!(
                "operandi.graph.groupPortRemove group:{id} port:{{{}}}",
                p.key
            ));
        }
        self.schematic.note = Some(match wires {
            0 => "Removed the port".to_owned(),
            1 => "Removed the port and 1 wire".to_owned(),
            n => format!("Removed the port and {n} wires"),
        });
        out.extend(super::schematic_select::folded("Remove Group Port", step));
    }

    /// A double-click on a port's name in a frame's bank starts typing a
    /// new one there (Sylvain, 2026-12-16). True when it did.
    pub(super) fn schematic_bank_rename_start(&mut self, hits: &Hits, view: &PageView) -> bool {
        let Some((port, at)) = &hits.label else {
            return false;
        };
        let Some(group) = graph_groups::parse_key(&port.node.0) else {
            return false;
        };
        let key = port.port.split_once(':').map_or("", |(_, k)| k).to_owned();
        let ports = graph_groups::ports(&self.editor.scene, &view.schematic, group);
        let Some(p) = ports.by_key(&key) else {
            return false;
        };
        self.schematic.bank_typing = Some(BankTyping {
            group,
            port: key,
            text: p.name.clone().unwrap_or_default(),
            at: *at,
        });
        true
    }

    /// The field over a bank name: Enter or clicking away names the port
    /// (one undo step), Esc leaves it as it was. Left empty, the port
    /// shows what it's wired to again.
    pub(super) fn schematic_bank_rename(&mut self, ui: &Ui, lines: &mut Vec<String>) {
        let Some(mut t) = self.schematic.bank_typing.clone() else {
            return;
        };
        let mut done = false;
        egui::Area::new(egui::Id::new("schematic-bank-name"))
            .fixed_pos(t.at.left_top())
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut t.text)
                        .desired_width(t.at.width().max(BANK_FIELD_MIN))
                        .hint_text("none"),
                );
                crate::controls::numeric_tab::register(ui, &field, Some(t.text.as_str()));
                field.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = true;
                } else if field.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let before = graph_groups::group(&self.editor.scene, t.group)
                        .and_then(|g| {
                            g.ports
                                .iter()
                                .find(|p| format!("#{}", p.id) == t.port)
                                .map(|p| p.name.clone())
                        })
                        .unwrap_or_default();
                    let to = t.text.trim();
                    if to != before {
                        lines.push(port_rename_line(t.group, &t.port, to));
                    }
                    done = true;
                }
            });
        self.schematic.bank_typing = (!done).then_some(t);
    }
}
