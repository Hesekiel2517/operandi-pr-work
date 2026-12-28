//! One level of a Node Material's graph as the Schematic draws it,
//! `mtlx:<id>` and inside its groups `mtlxgroup:<id>-<step>…` (node graph
//! plan 3.6 step 2, #2548; NG-311). Core reads the graph
//! (`mtlx_graph::build`, never a copy: UIC-244); this keeps the panel's
//! state on it and turns it into boxes and wires; `material_rows.rs` has a
//! box's rows and their values. Drawing and gestures:
//! `rigging/material_canvas.rs` and `rigging/material_values.rs`.
//!
//! A node lists its wired inputs and those the graph sets (Sylvain,
//! 2026-12-28); the side panel lists the others with their defaults. A
//! group's card shows the group's own port names (NG-311).
//!
//! The view's pan and zoom stay in `GraphWindow`, as for the other
//! material views, so the panel remembers them per level (NG-82).
use crate::Operandi;
use crate::node_canvas::model::{
    BoxId, BoxLook, CanvasBox, CanvasModel, Interaction, Port, PortDrag, PortRef as CanvasPort,
    Side, Wire,
};
use crate::node_canvas::{port_icons, schematic_look};
use crate::nodes::material_look;
use crate::nodes::material_rows::{self, Fields, Row, Shown, rows};
use crate::nodes::node_material_ui::GraphWindow;
use crate::nodes::schematic_level::LevelShell;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use operandi_core::node_graph::StoredGraph;
use operandi_core::nodes::graph_model::{Direction, Node, NodeKey, NodeRole, PortRef, PortType};
use operandi_core::nodes::mtlx_graph::{self, Address, GROUP, GraphLevel, INPUT_KEY, Step};
use operandi_core::rigging::node_rows::ARROW_W;
use operandi_core::shader_tree::ShaderTree;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A node box's least width, in page units.
pub(crate) const NODE_W: f32 = 176.;
/// The header's height and a row's: the rig's (NG-75).
pub(crate) const HEADER_H: f32 = 24.;
pub(crate) const ROW_H: f32 = 20.75;
/// Between two columns, and two nodes of a column, the layout makes.
const GAP_X: f32 = 60.;
const GAP_Y: f32 = 30.;
/// The least room between two nodes the graph puts side by side.
const LEAST_GAP: f32 = 8.;
/// What any other edit is told until the level can make it.
pub(crate) const VALUES_ONLY: &str = "Only values can be changed on a material graph for now";

/// One panel's Node Material level, kept in its `GraphWindow`.
#[derive(Default)]
pub(crate) struct MaterialLevel {
    pub(crate) shell: LevelShell,
    /// The level the selection belongs to; another one starts afresh.
    address: String,
    /// The level as last read, and the graph it was read from. Ids and the
    /// editor's revision both restart with a scene, so neither can tell
    /// that another scene's graph is shown now.
    read: Option<(StoredGraph, Arc<GraphLevel>)>,
    /// The boxes and wires drawn from that reading, with nothing selected:
    /// a large graph isn't laid out again every frame. The theme's text
    /// colour is live, so another one draws it afresh.
    pub(crate) drawn: Option<Drawn>,
    /// The vectors and colours shown opened into their parts, by address
    /// and input. The panel's own: it isn't saved.
    pub(crate) open: BTreeSet<(String, PortRef)>,
    /// The default a gesture is giving a value (`Shown::held`).
    pub(crate) held: Option<PortRef>,
    /// The value being dragged.
    pub(crate) dragged: Option<ValueDrag>,
}

/// A level laid out: what it was laid out from, and the result.
pub(crate) struct Drawn {
    of: Arc<GraphLevel>,
    text: Color32,
    shown: Shown,
    pub(crate) model: CanvasModel,
    /// Each box's value fields and arrows.
    pub(crate) fields: Arc<Fields>,
}

/// A drag on one value, in a node or in the side panel.
pub(crate) struct ValueDrag {
    pub(crate) input: PortRef,
    /// Its value now, not rounded as the graph's is.
    pub(crate) value: f64,
    /// The colour field's own gesture, for a colour.
    pub(crate) gesture: Option<u64>,
    /// The graph has had its first edit: the next ones continue it.
    pub(crate) sent: bool,
}

impl MaterialLevel {
    /// The level at `address`, not read yet, keeping what a new level
    /// keeps of this one.
    fn fresh(&mut self, address: String) -> Self {
        Self {
            shell: self.shell.fresh(),
            open: std::mem::take(&mut self.open),
            address,
            ..Self::default()
        }
    }

    /// `level` as the canvas shows it, with what is selected.
    pub(crate) fn model(&mut self, level: &Arc<GraphLevel>) -> CanvasModel {
        let text = theme::text();
        let here = self.open.iter().filter(|(at, _)| *at == self.address);
        let shown = Shown {
            open: here.map(|(_, port)| port.clone()).collect(),
            held: self.held.clone(),
        };
        let kept = self.drawn.take();
        let kept = kept.filter(|d| Arc::ptr_eq(&d.of, level) && d.text == text && d.shown == shown);
        let drawn = kept.unwrap_or_else(|| {
            let model = material_model(level, &shown);
            Drawn {
                of: level.clone(),
                text,
                fields: Arc::new(material_rows::fields(level, &shown, &model)),
                shown,
                model,
            }
        });
        let mut model = drawn.model.clone();
        self.drawn = Some(drawn);
        for b in &mut model.boxes {
            b.selected = self.shell.selected.contains(&b.id.0);
        }
        for w in &mut model.wires {
            w.selected = self.shell.selected_wires.contains(&w.id);
        }
        model
    }

    /// The value fields of the boxes last drawn.
    pub(crate) fn fields(&self) -> Arc<Fields> {
        let drawn = self.drawn.as_ref();
        drawn.map(|d| d.fields.clone()).unwrap_or_default()
    }

    /// Opens or closes `ports` of this level (NG-120).
    pub(crate) fn split(&mut self, ports: Vec<PortRef>, on: bool) {
        for port in ports {
            let key = (self.address.clone(), port);
            if on {
                self.open.insert(key);
            } else {
                self.open.remove(&key);
            }
        }
    }
}

/// The address of graph `graph` with `inside` gone into.
pub(crate) fn address(graph: u64, inside: &[(Step, String)]) -> Address {
    let path = inside.iter().map(|(step, _)| *step).collect();
    Address { graph, path }
}

/// The groups `address` goes into, each with its name, or `None` when one
/// isn't there.
pub(crate) fn inside(tree: &ShaderTree, address: &Address) -> Option<Vec<(Step, String)>> {
    let mut at = Address {
        graph: address.graph,
        path: Vec::new(),
    };
    let named = address.path.iter().map(|&step| {
        at.path.push(step);
        let level = mtlx_graph::build(tree, &at).ok()?;
        Some((step, level.name))
    });
    named.collect()
}

/// A port's name on the canvas: a part's is `fg.r`.
pub(crate) fn port_name(p: &PortRef) -> String {
    match &p.component {
        Some(part) => format!("{}.{part}", p.port),
        None => p.port.clone(),
    }
}

fn canvas_port(p: &PortRef, side: Side) -> CanvasPort {
    CanvasPort::new(p.node.to_string(), port_name(p), side)
}

/// Whether `level` is a group's inside.
pub(crate) fn inside_group(level: &GraphLevel) -> bool {
    level.graph.level.starts_with(mtlx_graph::GROUP_DOMAIN)
}

fn box_size(level: &GraphLevel, n: &Node, shown: &Shown) -> Vec2 {
    let [ins, outs] = [Direction::Input, Direction::Output].map(|d| rows(level, n, d, shown));
    let most = ins.len().max(outs.len()).max(1);
    let width = material_rows::box_width(level, n, &ins, &outs);
    egui::vec2(width, HEADER_H + ROW_H * most as f32)
}

/// How many wires lie between each node and the graph's end, at most.
/// A loop stops counting after as many rounds as there are nodes.
fn depths(level: &GraphLevel) -> Vec<usize> {
    let nodes = &level.graph.nodes;
    let index: BTreeMap<&NodeKey, usize> =
        nodes.iter().enumerate().map(|(i, n)| (&n.key, i)).collect();
    let wires: Vec<(usize, usize)> = (level.graph.wires.iter())
        .filter_map(|w| Some((*index.get(&w.from.node)?, *index.get(&w.to.node)?)))
        .collect();
    let mut depth = vec![0; nodes.len()];
    for _ in 0..nodes.len() {
        let mut moved = false;
        for &(a, b) in &wires {
            if depth[a] <= depth[b] {
                depth[a] = depth[b] + 1;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    depth
}

/// How far right each placed node moves to make room for the wide ones
/// before it: MaterialX counts in cells one node wide (`mtlx_graph::CELL`),
/// and a node is as wide as its names and values (NG-91).
fn shifts(level: &GraphLevel, sizes: &[Vec2]) -> Vec<f32> {
    let room = mtlx_graph::CELL[0] as f32 - LEAST_GAP;
    let nodes = level.graph.nodes.iter().zip(sizes).enumerate();
    let mut placed: Vec<(f32, usize, f32)> = nodes
        .filter_map(|(i, (n, size))| {
            let x = level.places.get(&n.key)?[0] as f32;
            Some((x, i, (size.x - room).max(0.)))
        })
        .collect();
    placed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = vec![0.; sizes.len()];
    // The nodes passed that end before this one, and the most they ask for.
    let (mut passed, mut most) = (0, 0_f32);
    for &(x, i, _) in &placed {
        while let Some(&(left, k, extra)) = placed.get(passed)
            && left + NODE_W <= x
        {
            most = most.max(out[k] + extra);
            passed += 1;
        }
        out[i] = most;
    }
    out
}

/// Where each node sits: where the graph puts it; a group's two ends on
/// either side of what it holds; any other node in columns by its distance
/// from the end, below the placed ones.
fn places(level: &GraphLevel, sizes: &[Vec2]) -> Vec<Pos2> {
    let nodes = &level.graph.nodes;
    let mut at: Vec<Option<Pos2>> = nodes
        .iter()
        .map(|n| level.places.get(&n.key))
        .map(|p| p.map(|[x, y]| Pos2::new(*x as f32, *y as f32)))
        .collect();
    for (at, by) in at.iter_mut().zip(shifts(level, sizes)) {
        if let Some(at) = at {
            at.x += by;
        }
    }
    let is_end = |n: &Node| inside_group(level) && n.role == NodeRole::Locked;
    let bounds = |at: &[Option<Pos2>]| {
        let mut all = Rect::NOTHING;
        for (p, size) in at.iter().zip(sizes) {
            if let Some(p) = p {
                all = all.union(Rect::from_min_size(*p, *size));
            }
        }
        all.is_finite().then_some(all)
    };
    let placed = bounds(&at);
    let origin = placed.map_or(Pos2::ZERO, |r| r.left_bottom() + egui::vec2(0., GAP_Y));
    let depth = depths(level);
    let free = |i: &usize| at[*i].is_none() && !is_end(&nodes[*i]);
    let left: Vec<usize> = (0..nodes.len()).filter(free).collect();
    let deepest = left.iter().map(|&i| depth[i]).max().unwrap_or(0);
    let mut below = vec![0.; deepest + 1];
    let widest = sizes.iter().fold(NODE_W, |w, s| w.max(s.x));
    for i in left {
        let d = depth[i];
        let x = (deepest - d) as f32 * (widest + GAP_X);
        at[i] = Some(origin + egui::vec2(x, below[d]));
        below[d] += sizes[i].y + GAP_Y;
    }
    let held = bounds(&at).unwrap_or(Rect::from_min_size(Pos2::ZERO, egui::Vec2::ZERO));
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| is_end(n)) {
        let y = held.center().y - sizes[i].y / 2.;
        let x = if n.key.to_string() == INPUT_KEY {
            held.left() - GAP_X - sizes[i].x
        } else {
            held.right() + GAP_X
        };
        at[i] = Some(Pos2::new(x, y));
    }
    at.into_iter().map(Option::unwrap_or_default).collect()
}

fn ports(rows: Vec<Row>, side: Side) -> impl Iterator<Item = Port> {
    rows.into_iter().enumerate().map(move |(k, row)| {
        let (colour, shape) = port_icons::card_look(&row.ty);
        Port {
            name: row.name,
            label: Some(row.label),
            indent: row.arrow.map_or(0., |_| ARROW_W),
            side,
            y: HEADER_H + ROW_H * (k as f32 + 0.5),
            colour,
            shape,
            drag: PortDrag::Refuse(VALUES_ONLY.to_owned()),
            declared: true,
            ..Port::default()
        }
    })
}

/// Whether the graph stops at `key`: it is broken, or named in a problem.
fn stops_at(level: &GraphLevel, key: &NodeKey) -> bool {
    level.broken.contains_key(key) || level.problems.iter().any(|p| p.node.as_ref() == Some(key))
}

fn node_box(level: &GraphLevel, n: &Node, shown: &Shown, (at, size): (Pos2, Vec2)) -> CanvasBox {
    // A red stripe on a node the graph can't render (NG-90b).
    let family = material_look::graph_family(!(n.broken || stops_at(level, &n.key)));
    let card = material_look::node_look(theme::text(), family, 1.);
    let group = n.kind == GROUP;
    let look = if group {
        // As a closed rig group (NG-311a): ▸, the double contour and the
        // go-in mark.
        BoxLook {
            lead: Some('▸'),
            contour: Some(schematic_look::STACK_CONTOUR),
            ..card
        }
    } else if n.role == NodeRole::Locked {
        BoxLook {
            header: Some(schematic_look::LOCKED_HEADER),
            ..card
        }
    } else {
        card
    };
    let ins = rows(level, n, Direction::Input, shown);
    let outs = rows(level, n, Direction::Output, shown);
    let value_w = material_rows::value_width(level, n, &ins);
    let ins = ports(ins, Side::Input);
    let outs = ports(outs, Side::Output);
    CanvasBox {
        display: Default::default(),
        raised: false,
        banks: None,
        resize_min: None,
        value_w,
        id: BoxId::new(n.key.to_string()),
        rect: [at.x, at.y, size.x, size.y],
        ports: ins.chain(outs).collect(),
        hidden: false,
        title: n.label.clone(),
        icon: None,
        header_h: HEADER_H,
        look,
        selected: false,
        movable: false,
        opens: group,
    }
}

/// The type at one end of a wire, for its colour.
fn end_type(level: &GraphLevel, p: &PortRef) -> PortType {
    if p.component.is_some() {
        return PortType::Number;
    }
    let node = level.graph.node(&p.node);
    node.and_then(|n| n.port(Direction::Output, &p.port))
        .map_or(PortType::Number, |port| port.ty.clone())
}

/// The level as the canvas shows it, nothing selected. A wire's id is its
/// input end (NG-30).
fn material_model(level: &GraphLevel, shown: &Shown) -> CanvasModel {
    let nodes = &level.graph.nodes;
    let sizes: Vec<Vec2> = nodes.iter().map(|n| box_size(level, n, shown)).collect();
    let boxes: Vec<CanvasBox> = (nodes
        .iter()
        .zip(places(level, &sizes).into_iter().zip(sizes)))
    .map(|(n, place)| node_box(level, n, shown, place))
    .collect();
    let there = |p: &PortRef| level.graph.node(&p.node).is_some();
    let wires = (level.graph.wires.iter())
        .filter(|w| there(&w.from) && there(&w.to))
        .map(|w| Wire {
            id: w.to.to_string(),
            from: canvas_port(&w.from, Side::Output),
            to: canvas_port(&w.to, Side::Input),
            colour: port_icons::card_colour(&end_type(level, &w.from)),
            ..Wire::default()
        })
        .collect();
    CanvasModel {
        interaction: Interaction::Edit,
        boxes,
        wires,
        ..CanvasModel::default()
    }
}

/// The step the group card `key` opens on `address`, if it is one.
pub(crate) fn step_into(g: &StoredGraph, address: &Address, key: &str) -> Option<Step> {
    let (_, name) = key.split_once(':')?;
    if let Some(mx) = &g.materialx {
        let doc = mx.document().ok()?;
        let groups = mtlx_graph::nodegraphs(&doc, &mx.material);
        return groups.iter().position(|n| n == name).map(Step::NodeGraph);
    }
    let shown = blender_scope(g, address);
    let node = shown.material.nodes.iter().find(|n| n.name == name)?;
    let group = node.group_name()?;
    let at = g.groups.iter().position(|x| x.name == group)?;
    Some(Step::Group(at))
}

/// A Blender-style graph with only the nodes `address` shows, for its
/// values.
pub(crate) fn blender_scope(g: &StoredGraph, address: &Address) -> StoredGraph {
    let mut out = g.clone();
    if let Some(Step::Group(k)) = address.path.last()
        && let Some(group) = g.groups.get(*k)
    {
        out.material.name = group.name.clone();
        out.material.nodes = group.nodes.clone();
        out.material.links = group.links.clone();
        out.material.exposed.clear();
    }
    out
}

impl GraphWindow {
    /// Whether this is a Node Material's graph, not a Material Group.
    pub(crate) fn on_graph(&self) -> bool {
        self.group.is_none() && self.graph.is_some()
    }

    /// The shell with the window's view, which another level may have set.
    /// Zoom 0 asks for a fit.
    pub(crate) fn level_view_in(&mut self) {
        let view = &mut self.level.shell.view;
        view.pan = self.pan;
        view.fitted = self.zoom > 0.;
        if view.fitted {
            view.zoom = self.zoom;
        }
    }

    /// The window's view from the shell's; a fit still due stays asked for.
    pub(crate) fn level_view_out(&mut self) {
        let view = &self.level.shell.view;
        self.pan = view.pan;
        self.zoom = if view.fitted { view.zoom } else { 0. };
    }
}

impl Operandi {
    /// The level the graph window shows, read again only when the graph or
    /// the layers using it change. A
    /// group that's gone takes the window back to the graph's top.
    pub(crate) fn material_level(&mut self) -> Result<Arc<GraphLevel>, String> {
        let tree = &self.editor.scene.shader_tree;
        let w = &mut self.graph_window;
        let graph = w.graph.ok_or("No graph is shown")?;
        let at = address(graph, &w.inside).to_string();
        if w.level.address != at {
            w.level = w.level.fresh(at);
        }
        let stored = tree.node_graphs.get(graph);
        if let Some((of, level)) = &w.level.read
            && stored == Some(of)
            && level.used_by == mtlx_graph::used_by(tree, graph)
        {
            return Ok(level.clone());
        }
        let level = match mtlx_graph::build(tree, &address(graph, &w.inside)) {
            Err(_) if !w.inside.is_empty() => {
                w.inside.clear();
                w.zoom = 0.;
                let top = address(graph, &[]);
                w.level = w.level.fresh(top.to_string());
                mtlx_graph::build(tree, &top)?
            }
            other => other?,
        };
        let level = Arc::new(level);
        w.level.read = stored.map(|g| (g.clone(), level.clone()));
        Ok(level)
    }
}
