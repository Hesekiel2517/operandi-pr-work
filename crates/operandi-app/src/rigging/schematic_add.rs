//! Adding on the rig's Schematic, as on every other graph (Sylvain,
//! 2026-12-31): the Add browser on empty space (Tab, or Add Node… in its
//! menu, NG-170, NG-457), on a wire let go there (NG-173) and into a wire
//! (NG-458). It lists only what fits. "Nodegraph Ports" comes first when a
//! wire asks: a new local or global port for an output (NG-188), the ports
//! an input can use (NG-189). What is added, its wires and the room made
//! for it are one undo step.
//!
//! A choice is tried on a copy of the scene, with the commands the real one
//! runs: what they refuse isn't listed, and the lines that worked are the
//! lines run.

use super::material_add::between;
use super::schematic_canvas::RigModel;
use super::schematic_display::NodeLook;
use super::schematic_ng_ports::PortDraft;
use super::schematic_select::{folded, unwire_line};
use super::schematic_ui::connect_line;
use super::stack_frames::in_frame;
use crate::add_browser::{Catalog, Entry};
use crate::node_canvas::model::{BoxId, CanvasBox, CanvasModel, Display, PortRef, Side};
use crate::*;
use operandi_core::nodes::graph_model::PortType;
use operandi_core::rig_schematic::{self, Schematic};
use operandi_core::rigging::graph_connect::with_item_ends;
use operandi_core::rigging::{
    composed_ports, graph_delete, graph_groups, graph_port_attach, graph_ports, schematic_layout,
    wire_loops,
};
use operandi_core::schematic_pages::{PageId, PageView};
use std::result::Result;

/// The Add browser's key for the rig, and its root folders.
const KEY: &str = "schematic-add";
const PORTS: &str = "Nodegraph Ports";
const NODES: &str = "Nodes";
/// The value nodes' family (NG-253).
const VALUE: &str = "Value";

const NOT_HERE: &str = "A node can't go into this wire: only into one between two rig nodes";
const NONE_FITS: &str = "Nothing in the list fits this wire";
const GROUP_PORT: &str = "Wire a group's port to a node: nothing is added from it";
const UNBOUND: &str = "This nodegraph port has no source yet: wire an output to it first";

/// A node's key and one of its ports.
type End = (String, String);

/// Where what is picked goes, places in page units.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AddTo {
    /// On empty space, with no wire.
    At([f32; 2]),
    /// At the end of a wire dragged from this port.
    From(PortRef, [f32; 2]),
    /// Into the rig wire from this output to this input.
    Into(End, End),
}

/// The open list.
#[derive(Clone, Debug)]
pub(crate) struct RigAdd {
    to: AddTo,
    entries: Vec<Entry>,
}

/// What the new node's wires join, and the port instance that gives the
/// first one, if it is one.
#[derive(Default)]
struct Around {
    from: Option<End>,
    into: Option<End>,
    instance: Option<(u64, usize)>,
}

fn around(scene: &operandi_core::Scene, to: &AddTo) -> Result<Around, String> {
    let port = match to {
        AddTo::At(_) => return Ok(Around::default()),
        AddTo::Into(from, into) => {
            return Ok(Around {
                from: Some(from.clone()),
                into: Some(into.clone()),
                instance: None,
            });
        }
        AddTo::From(port, _) => port,
    };
    if graph_groups::parse_key(&port.node.0).is_some() {
        return Err(GROUP_PORT.into());
    }
    let mut around = Around::default();
    let mut end = (port.node.0.clone(), port.port.clone());
    if let Some((id, n)) = graph_ports::parse_key(&port.node.0) {
        let p = graph_ports::ports(scene).iter().find(|p| p.id == id);
        let p = p.filter(|p| !p.node.is_empty()).ok_or(UNBOUND)?;
        end = (p.node.clone(), p.channel.clone());
        around.instance = Some((id, n));
    }
    match port.side {
        Side::Output => around.from = Some(end),
        Side::Input => around.into = Some(end),
    }
    Ok(around)
}

/// A copy of the scene the lines are tried on, and those that worked.
#[derive(Clone)]
struct Trial {
    editor: Editor,
    lines: Vec<String>,
}

impl Trial {
    fn new(editor: &Editor) -> Self {
        Self {
            editor: editor.clone(),
            lines: vec![],
        }
    }

    fn run(&mut self, line: String) -> Result<(), String> {
        match operandi_core::command_line::run_line(&mut self.editor, &line) {
            Some(Ok(_)) => {
                self.lines.push(line);
                Ok(())
            }
            Some(Err(e)) => Err(e.to_string()),
            None => Err(format!("Can't run {line}")),
        }
    }

    /// The whole rig level, with nodes for `ends`.
    fn model(&self, ends: &[&str]) -> Schematic {
        let e = &self.editor;
        let model = rig_schematic::build_with_drivers(&e.scene, &e.eval.driver_catalog());
        with_item_ends(model, &e.scene, ends)
    }

    fn connect(&mut self, from: &End, to: &End) -> Result<(), String> {
        let model = self.model(&[&from.0, &to.0]);
        let looped = wire_loops::refusal(&self.editor.scene, (&from.0, &from.1), (&to.0, &to.1));
        if let Some(why) = looped {
            return Err(why);
        }
        self.run(connect_line(&model, &from.0, &from.1, &to.0, &to.1)?)
    }

    /// Shows `from`'s channel as an output when it isn't one yet (its wire
    /// came out of the "+" menu).
    fn map(&mut self, from: &End) -> Result<(), String> {
        let model = self.model(&[&from.0]);
        let node = model.nodes.iter().find(|n| n.key == from.0);
        let node = node.ok_or("That node is gone")?;
        if node.piece || composed_ports::lists(&node.outputs, &from.1) {
            return Ok(());
        }
        let (key, channel) = from;
        self.run(format!(
            "operandi.graph.map node:{key} channel:{{{channel}}} as:output"
        ))
    }

    /// Takes away the wire between `from` and `into`.
    fn unwire(&mut self, from: &End, into: &End) -> Result<(), String> {
        let model = self.model(&[]);
        let wire = composed_ports::replaced(&model, &into.0, &into.1)
            .into_iter()
            .find(|w| (&w.from, &w.from_port, &w.to_port) == (&from.0, &from.1, &into.1))
            .and_then(graph_delete::wire_selection)
            .ok_or(NOT_HERE)?;
        self.run(unwire_line(&wire))
    }

    /// A new node of `kind` (`mod.math`), wired as `around` says: its key.
    fn node(&mut self, kind: &str, around: &Around) -> Result<String, String> {
        let input = match &around.from {
            Some(from) => Some(self.input_for(kind, from)?),
            None => None,
        };
        if let Some(from) = &around.from {
            self.map(from)?;
            if let Some(into) = &around.into {
                self.unwire(from, into)?;
            }
        }
        let key = format!("piece:{}", self.editor.scene.next_id);
        let id = kind.strip_prefix("mod.").unwrap_or(kind);
        // `item:0`: it belongs to no item, whatever is selected (NG-356).
        self.run(format!("operandi.rig.modifierAdd kind:{id} item:0"))?;
        if let (Some(from), Some(input)) = (&around.from, input) {
            self.connect(from, &(key.clone(), input.to_owned()))?;
            if let Some((port, n)) = around.instance {
                let feeds = graph_ports::feed(&key, input);
                self.run(format!(
                    "operandi.graph.ngPortFeed port:{port} instance:{n} feeds:{{{feeds}}}"
                ))?;
            }
        }
        if let Some(into) = &around.into {
            let ty = self.port_type(into, false)?;
            if !PortType::Number.connects_to(&ty) {
                return Err(NONE_FITS.into());
            }
            self.connect(&(key.clone(), "out".to_owned()), into)?;
        }
        Ok(key)
    }

    /// The input of a new `kind` that takes what `from` gives: the first
    /// one with no setting of its own, such as A, else the first.
    fn input_for(&self, kind: &str, from: &End) -> Result<&'static str, String> {
        let ty = self.port_type(from, true)?;
        let node = operandi_core::rig::modifier(kind).ok_or("No such node")?;
        let takes = |i: &&operandi_core::nodes::value_nodes::Input| ty.connects_to(&i.ty);
        let mut fit = node.inputs.iter().filter(takes);
        let free = fit.clone().find(|i| i.setting.is_none());
        Ok(free.or_else(|| fit.next()).ok_or(NONE_FITS)?.name)
    }

    fn port_type(&self, (key, port): &End, output: bool) -> Result<PortType, String> {
        let model = self.model(&[key]);
        let node = model.nodes.iter().find(|n| &n.key == key);
        let look = NodeLook {
            scene: &self.editor.scene,
            compact: false,
            expanded: None,
            metrics: &Default::default(),
            vertical: false,
        };
        Ok(look.port_type(node.ok_or("That node is gone")?, port, output))
    }

    /// Whether the nodegraph port `p` can feed `into`.
    fn feeds(&self, p: &graph_ports::GraphPort, into: &End) -> bool {
        let from = (p.node.clone(), p.channel.clone());
        if !p.is_bound(&self.model(&[])) {
            // It only records its inputs until it has a source (NG-69).
            return true;
        }
        let fits = match (self.port_type(&from, true), self.port_type(into, false)) {
            (Ok(a), Ok(b)) => a.connects_to(&b),
            _ => false,
        };
        fits && self.clone().connect(&from, into).is_ok()
    }
}

fn entry(id: String, label: String, folder: &[&str]) -> Entry {
    Entry {
        id,
        label,
        folder: folder.iter().map(|f| (*f).to_owned()).collect(),
        icon: None,
    }
}

/// The nodegraph ports a wire from `port` can make or use.
fn port_entries(trial: &Trial, port: &PortRef, around: &Around) -> Vec<Entry> {
    let scene = &trial.editor.scene;
    let ports = graph_ports::ports(scene);
    if around.instance.is_some() {
        return vec![];
    }
    let listed = |id: String, label: String| entry(id, label, &[PORTS]);
    if let Some(into) = &around.into {
        let usable = ports.iter().filter(|p| trial.feeds(p, into));
        return usable
            .map(|p| listed(format!("use:{}", p.id), p.name.clone()))
            .collect();
    }
    if let Some(p) = graph_ports::port_from(scene, &port.node.0, &port.port) {
        // One port per output: another place for it (NG-188).
        let label = format!("Another instance of \"{}\"", p.name);
        return vec![listed(format!("another:{}", p.id), label)];
    }
    let mut out = vec![
        listed("port:local".into(), "Local nodegraph port".into()),
        listed("port:global".into(), "Global nodegraph port".into()),
    ];
    let model = trial.model(&[]);
    let unbound = ports.iter().filter(|p| !p.is_bound(&model));
    out.extend(unbound.map(|p| listed(format!("bind:{}", p.id), format!("Bind \"{}\"", p.name))));
    out
}

/// What can go where `to` says, or why nothing can.
fn offers(editor: &Editor, to: &AddTo) -> Result<Vec<Entry>, String> {
    let around = around(&editor.scene, to)?;
    let trial = Trial::new(editor);
    let mut out = match to {
        AddTo::From(port, _) => port_entries(&trial, port, &around),
        _ => vec![],
    };
    let mut why = None;
    for kind in operandi_core::rig::MODIFIERS {
        match trial.clone().node(kind, &around) {
            Ok(_) => {
                let label = operandi_core::rig::label(kind).to_owned();
                out.push(entry(format!("node:{kind}"), label, &[NODES, VALUE]));
            }
            Err(e) => why = Some(e),
        }
    }
    if out.is_empty() {
        return Err(why.unwrap_or_else(|| NONE_FITS.into()));
    }
    Ok(out)
}

/// The boxes that make room on the page, with x along the flow: not a
/// stack's own nodes, nor nodegraph ports, which follow their nodes.
fn room(built: &RigModel, vertical: bool) -> CanvasModel {
    let turn = |[x, y, w, h]: [f32; 4]| if vertical { [y, x, h, w] } else { [x, y, w, h] };
    let boxes = built.model.boxes.iter();
    let boxes = boxes.filter(|b| !b.hidden && b.display != Display::Pin && !in_frame(&b.id.0));
    CanvasModel {
        boxes: boxes
            .map(|b| CanvasBox {
                id: b.id.clone(),
                rect: turn(b.rect),
                movable: b.movable,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// The open group a node added at `at` joins: the innermost frame there,
/// or the group the tab shows the inside of.
fn group_at(built: &RigModel, inside: Option<u64>, at: [f32; 2]) -> Option<u64> {
    let p = Pos2::new(at[0], at[1]);
    let frames = built.model.boxes.iter().rev();
    let mut frames = frames.filter(|b| b.display == Display::Frame && !b.hidden);
    frames
        .find_map(|b| {
            let g = graph_groups::parse_key(&b.id.0)?;
            b.page_rect().contains(p).then_some(g)
        })
        .or(inside)
}

impl Operandi {
    /// Opens the list at `screen` with what fits `to`; when nothing does,
    /// the reason shows by the pointer.
    pub(super) fn schematic_add_open(&mut self, to: AddTo, screen: Pos2) {
        let entries = match offers(&self.editor, &to) {
            Ok(entries) => entries,
            Err(why) => {
                self.schematic.canvas.refuse(why.clone());
                self.status = why;
                return;
            }
        };
        let (state, anchor) = self
            .add_browsers
            .entry(KEY)
            .or_insert_with(|| (Default::default(), Rect::NOTHING));
        state.open = true;
        state.opened();
        *anchor = Rect::from_min_size(screen, egui::Vec2::ZERO);
        self.schematic.adding = Some(RigAdd { to, entries });
    }

    /// Opens the list for canvas wire `id` of the page (NG-458).
    pub(super) fn schematic_add_into(&mut self, view: &PageView, id: &str, screen: Pos2) {
        // Only a wire drawn whole between its two nodes has a plain number:
        // its place among the page's rig wires.
        let wire = id
            .parse()
            .ok()
            .and_then(|i: usize| view.schematic.wires.get(i));
        let Some(w) = wire else {
            self.schematic.canvas.refuse(NOT_HERE.into());
            self.status = NOT_HERE.into();
            return;
        };
        let from = (w.from.clone(), w.from_port.clone());
        let into = (w.to.clone(), w.to_port.clone());
        self.schematic_add_open(AddTo::Into(from, into), screen);
    }

    /// The empty-space menu's Add Node… at page point `at`; whether it was
    /// clicked.
    pub(super) fn schematic_add_menu(
        &mut self,
        ui: &mut Ui,
        at: Option<Pos2>,
        screen: Pos2,
    ) -> bool {
        let Some(at) = at else {
            return false;
        };
        let about = "Add a node here, not wired to anything (also Tab over the graph)";
        let clicked = ui.button("Add Node…").on_hover_text(about).clicked();
        if clicked {
            self.schematic_add_open(AddTo::At([at.x, at.y]), screen);
        }
        clicked
    }

    /// Tab over the page (into the one selected wire, else at the pointer)
    /// and the open list. Called once a frame.
    pub(super) fn schematic_add_browser(
        &mut self,
        ui: &Ui,
        (built, page, view): (&RigModel, PageId, &PageView),
        over: bool,
    ) {
        if over
            && self.schematic.adding.is_none()
            && let (Some(p), Some(t)) = (ui.ctx().pointer_latest_pos(), self.schematic.transform)
            && self.take_add_key(ui)
        {
            let mut picked = built.model.wires.iter().filter(|w| w.selected);
            match (picked.next(), picked.next()) {
                (Some(w), None) => self.schematic_add_into(view, &w.id, p),
                _ => {
                    let at = t.to_page(p);
                    self.schematic_add_open(AddTo::At([at.x, at.y]), p);
                }
            }
        }
        let Some(add) = self.schematic.adding.clone() else {
            return;
        };
        let catalog = Catalog {
            roots: vec![PORTS.into(), NODES.into()],
            entries: add.entries.clone(),
            plain: false,
            noted_roots: Vec::new(),
        };
        let picked = self.show_add_browser(ui.ctx(), KEY, "Add Node", catalog);
        let open = self.add_browsers.get(KEY).is_some_and(|(s, _)| s.open);
        if picked.is_some() || !open {
            self.schematic.adding = None;
            if let Some((state, _)) = self.add_browsers.get_mut(KEY) {
                state.close();
            }
        }
        if let Some(id) = picked
            && let Err(why) = self.schematic_add_picked(&add.to, &id, (built, page, view))
        {
            self.status = why;
        }
    }

    /// Adds entry `id` where `to` says and selects it.
    pub(super) fn schematic_add_picked(
        &mut self,
        to: &AddTo,
        id: &str,
        (built, page, view): (&RigModel, PageId, &PageView),
    ) -> Result<(), String> {
        let (what, name) = id.split_once(':').ok_or("Nothing picked")?;
        if what == "node" {
            return self.schematic_add_node(to, name, (built, page, view));
        }
        let AddTo::From(port, at) = to else {
            return Err("Nodegraph ports are made from a wire".into());
        };
        let at = graph_ports_at(*at);
        let draft = PortDraft {
            from: port.clone(),
            at,
            name: graph_ports::default_name(&self.editor.scene, &port.node.0, &port.port),
            global: name == "global",
        };
        let number = || name.parse().map_err(|_| "No such port".to_owned());
        let lines = match what {
            "port" => self.schematic_port_create_lines(page, view, &draft),
            "bind" => self.schematic_port_bind_lines(page, view, number()?, &draft),
            "another" => self.schematic_port_another_lines(page, view, number()?, at),
            "use" => self.schematic_port_feed_lines(page, view, number()?, None, port, at),
            _ => return Err("Nothing picked".into()),
        };
        let before = self.port_instances();
        self.schematic_run(lines);
        // Selected, so its name and scope are in its box (NG-189).
        let after = self.port_instances();
        if let Some(new) = after.into_iter().find(|k| !before.contains(k)) {
            self.schematic_pick_only(new);
        }
        Ok(())
    }

    fn port_instances(&self) -> Vec<String> {
        graph_ports::ports(&self.editor.scene)
            .iter()
            .flat_map(|p| (0..p.instances.len()).map(|n| graph_ports::instance_key(p.id, n)))
            .collect()
    }

    fn schematic_pick_only(&mut self, key: String) {
        self.schematic.selected_wires.clear();
        self.schematic.selected_port_wires.clear();
        self.schematic.selected_nodes = [key].into_iter().collect();
    }

    /// Adds a node of `kind`, its wires, its place and the room it needs.
    fn schematic_add_node(
        &mut self,
        to: &AddTo,
        kind: &str,
        (built, page, view): (&RigModel, PageId, &PageView),
    ) -> Result<(), String> {
        let around = around(&self.editor.scene, to)?;
        let mut trial = Trial::new(&self.editor);
        // A page not saved yet is saved as it is shown.
        let ws = match page {
            PageId::Saved(ws) => ws,
            _ => {
                trial.run(self.schematic_save_line(page, view, &[]))?;
                let pages = &trial.editor.scene.animation.rig.workspaces;
                pages.last().ok_or("No page to add to")?.id
            }
        };
        let page = PageId::Saved(ws);
        let key = trial.node(kind, &around)?;
        let vertical = self.schematic_vertical();
        let size = self.schematic_new_size(&trial, &key, vertical)?;
        let flow = usize::from(vertical);
        let (at, group) = match to {
            AddTo::Into(from, into) => {
                let ends = (from.0.as_str(), into.0.as_str());
                let ([x, y], moved) = between(&room(built, vertical), ends, size[flow])
                    .ok_or("That wire isn't on this page")?;
                let turn = |[x, y]: [f32; 2]| if vertical { [y, x] } else { [x, y] };
                let moved = moved.into_iter().map(|(k, p)| (k, turn(p))).collect();
                for line in self.schematic_room_lines(built, view, page, moved) {
                    trial.run(line)?;
                }
                // Between two members it joins their group.
                let scene = &self.editor.scene;
                let group = graph_groups::parent_of(scene, ends.0);
                let same = group == graph_groups::parent_of(scene, ends.1);
                (turn([x, y]), group.filter(|_| same))
            }
            AddTo::At(p) => (*p, group_at(built, self.schematic.inside, *p)),
            AddTo::From(port, p) => {
                let mut at = *p;
                if port.side == Side::Input {
                    // Its output is where the wire was let go.
                    at[flow] -= size[flow];
                }
                (at, group_at(built, self.schematic.inside, *p))
            }
        };
        trial.run(self.schematic_save_line(page, view, &[(key.clone(), at.map(f32::round))]))?;
        if let Some(g) = group {
            let group = graph_groups::group_key(g);
            trial.run(format!(
                "operandi.graph.groupMove nodes:{{{key}}} group:{group}"
            ))?;
        }
        let label = format!("Add {}", operandi_core::rig::label(kind));
        self.schematic_run(folded(&label, trial.lines));
        let id = key.strip_prefix("piece:").and_then(|i| i.parse().ok());
        self.schematic_pick_only(key);
        // #1194: a new Expression asks for its formula straight away.
        if let Some(id) = id.filter(|_| kind == "mod.expression") {
            self.open_expression_edit(id);
        }
        Ok(())
    }

    /// The size node `key` of the trial is drawn at.
    fn schematic_new_size(
        &self,
        trial: &Trial,
        key: &str,
        vertical: bool,
    ) -> Result<[f32; 2], String> {
        let model = trial.model(&[]);
        let node = model.nodes.iter().find(|n| n.key == key);
        let node = node.ok_or("The new node doesn't show")?;
        Ok(if self.schematic_compact() {
            schematic_layout::compact_size(node, vertical)
        } else {
            schematic_layout::expanded_size(node, &Default::default())
        })
    }

    /// The lines that move `moved` to make room, with their nodegraph
    /// ports (NG-189a).
    fn schematic_room_lines(
        &mut self,
        built: &RigModel,
        view: &PageView,
        page: PageId,
        moved: Vec<(String, [f32; 2])>,
    ) -> Vec<String> {
        let mut places = moved;
        let corner = |key: &str| {
            let b = built.model.boxes.iter().find(|b| b.id == BoxId::new(key));
            b.map(|b| [b.rect[0], b.rect[1]])
        };
        if let PageId::Saved(ws) = page {
            let moves: Vec<_> = places
                .iter()
                .filter_map(|(k, to)| Some((k.clone(), corner(k)?, *to)))
                .collect();
            let ports = graph_port_attach::followers(&self.editor.scene, ws, &moves);
            places.extend(
                ports
                    .into_iter()
                    .map(|(id, n, at)| (graph_ports::instance_key(id, n), at)),
            );
        }
        for (key, at) in &mut places {
            *at = built.saved_place(key, *at);
        }
        self.schematic_place_lines(built, view, page, places)
    }
}

/// Where a nodegraph port goes for a wire let go at `at`: its dot there.
fn graph_ports_at(at: [f32; 2]) -> [f32; 2] {
    [
        at[0].round(),
        (at[1] - graph_port_attach::PIN_H / 2.).round(),
    ]
}

#[cfg(test)]
#[path = "schematic_add_tests.rs"]
pub(super) mod tests;
