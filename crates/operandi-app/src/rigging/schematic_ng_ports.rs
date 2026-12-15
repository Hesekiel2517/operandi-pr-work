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

use crate::node_canvas::model::{
    BoxId, BoxLook, CanvasBox, Display, Port, PortDrag, PortRef, Side, Wire,
};
use crate::node_canvas::view::Transform;
use crate::*;
use operandi_core::rigging::graph_ports::{self, GraphPort};
use operandi_core::schematic_pages::{PageId, PageView};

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

/// The instance's port name on its box.
const IN_PORT: &str = "in";
/// The instance box's height, and its width around the name, in page units.
const BOX_H: f32 = 20.;
const BOX_PAD: f32 = 22.;
/// Average width of a name character, in page units, to size the box.
const CHAR_W: f32 = 6.5;
/// The dashed ring around the instance's dot: radius, dash and gap, in
/// page units, and how much wider a global port's ring is (NG-127c).
const RING_RADIUS: f32 = 8.;
const RING_DASH: f32 = 2.5;
const RING_GAP: f32 = 2.;
const RING_GLOBAL: f32 = 2.5;
const RING_STROKE: f32 = 1.2;
/// The dialog's width, in points.
const DIALOG_W: f32 = 180.;

/// The instance's box on `ws`, if the port has one there.
fn instance_box(
    ui: &Ui,
    p: &GraphPort,
    ws: u64,
    colour: Color32,
    selected: bool,
) -> Option<CanvasBox> {
    let i = p.instances.iter().find(|i| i.workspace == ws)?;
    let w = BOX_PAD + CHAR_W * p.name.chars().count() as f32;
    let visuals = ui.visuals();
    Some(CanvasBox {
        display: Display::Expanded,
        raised: false,
        id: BoxId::new(graph_ports::instance_key(p.id)),
        rect: [i.x, i.y, w, BOX_H],
        ports: vec![Port {
            shape: Default::default(),
            name: IN_PORT.to_owned(),
            side: Side::Input,
            y: BOX_H / 2.,
            label: None,
            label_colour: None,
            colour,
            drag: PortDrag::None,
            drops_ignored: true,
            removable: false,
            declared: true,
            button: false,
        }],
        hidden: false,
        title: p.name.clone(),
        header_h: BOX_H,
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
    })
}

/// Adds the page's port instances and their wires from their sources.
pub(super) fn add_instances(
    ui: &Ui,
    look: &super::schematic_display::NodeLook,
    view: &PageView,
    page: PageId,
    selected: &std::collections::BTreeSet<String>,
    built: &mut super::schematic_canvas::RigModel,
) {
    let PageId::Saved(ws) = page else {
        return;
    };
    for p in graph_ports::ports(look.scene) {
        let source = view.schematic.nodes.iter().find(|n| n.key == p.node);
        let colour = source.map_or(ui.visuals().weak_text_color(), |n| {
            crate::node_canvas::port_looks::wire_colour(&look.port_type(n, &p.channel, true))
        });
        let key = graph_ports::instance_key(p.id);
        let Some(b) = instance_box(ui, p, ws, colour, selected.contains(&key)) else {
            continue;
        };
        built.model.boxes.push(b);
        if source.is_some() && view.positions.contains_key(&p.node) {
            built.push_display_wire(Wire {
                id: key.clone(),
                from: PortRef::new(&p.node, &p.channel, Side::Output),
                to: PortRef::new(&key, IN_PORT, Side::Input),
                colour,
                selected: false,
                ignores_pointer: true,
            });
        }
    }
}

/// The dashed rings around the page's instance dots (NG-127c).
pub(super) fn paint_rings(ui: &Ui, scene: &operandi_core::Scene, page: PageId, t: Transform) {
    let PageId::Saved(ws) = page else {
        return;
    };
    let colour = ui.visuals().text_color().gamma_multiply(0.7);
    for p in graph_ports::ports(scene) {
        let Some(i) = p.instances.iter().find(|i| i.workspace == ws) else {
            continue;
        };
        let centre = t.to_screen(pos2(i.x, i.y + BOX_H / 2.));
        let r = (RING_RADIUS + if p.global { RING_GLOBAL } else { 0. }) * t.zoom;
        let around = std::f32::consts::TAU * r;
        let step = (RING_DASH + RING_GAP) * t.zoom;
        let dashes = (around / step).floor().max(4.) as usize;
        let dash = std::f32::consts::TAU / dashes as f32 * RING_DASH / (RING_DASH + RING_GAP);
        for d in 0..dashes {
            let a = d as f32 * std::f32::consts::TAU / dashes as f32;
            let at = |a: f32| centre + r * vec2(a.cos(), a.sin());
            ui.painter()
                .line_segment([at(a), at(a + dash)], Stroke::new(RING_STROKE, colour));
        }
    }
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
                        let ok = ui.add_enabled(!empty, egui::Button::new("Create"));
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
        let PageId::Saved(ws) = page else {
            return;
        };
        places.retain(|(key, at)| {
            let Some(id) = graph_ports::parse_key(key) else {
                return true;
            };
            lines.push(format!(
                "operandi.graph.ngPortMove port:{id} workspace:{ws} at:{}/{}",
                at[0].round(),
                at[1].round()
            ));
            false
        });
    }
}
