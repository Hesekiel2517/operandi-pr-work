//! One level of a Node Material's graph as the Schematic draws it,
//! `mtlx:<id>` and inside its groups `mtlxgroup:<id>-<step>…` (node graph
//! plan 3.6 step 2, #2548; NG-311). Core reads the graph
//! (`mtlx_graph::build`, never a copy: UIC-244); this keeps the panel's
//! state on it and turns it into boxes and wires. Drawing and gestures:
//! `rigging/material_canvas.rs`.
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
use crate::nodes::node_material_ui::GraphWindow;
use crate::nodes::schematic_level::LevelShell;
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect};
use operandi_core::node_graph::StoredGraph;
use operandi_core::nodes::graph_model::{Direction, Node, NodeKey, NodeRole, PortRef, PortType};
use operandi_core::nodes::mtlx_graph::{
    self, Address, GROUP, GraphLevel, INPUT_KEY, OwnValue, Step,
};
use operandi_core::shader_tree::ShaderTree;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A node box's width, in page units.
const NODE_W: f32 = 176.;
/// The header's height and a row's: the rig's (NG-75).
const HEADER_H: f32 = 24.;
const ROW_H: f32 = 20.75;
/// Between two columns, and two nodes of a column, the layout makes.
const GAP_X: f32 = 60.;
const GAP_Y: f32 = 30.;
/// How far a part's name is set in under its port's (NG-121).
const PART_INDENT: &str = "    ";
/// What an edit is told until the level can make it.
pub(crate) const VIEW_ONLY: &str = "Material graphs can only be viewed here for now";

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
    pub(crate) drawn: Option<(Arc<GraphLevel>, Color32, CanvasModel)>,
}

impl MaterialLevel {
    /// The level at `address`, not read yet, keeping what a new level
    /// keeps of `shell`.
    fn fresh(shell: &LevelShell, address: String) -> Self {
        Self {
            shell: shell.fresh(),
            address,
            ..Self::default()
        }
    }

    /// `level` as the canvas shows it, with what is selected.
    pub(crate) fn model(&mut self, level: &Arc<GraphLevel>) -> CanvasModel {
        let text = theme::text();
        let kept = self.drawn.take();
        let kept = kept.filter(|(of, t, _)| Arc::ptr_eq(of, level) && *t == text);
        let drawn = kept.unwrap_or_else(|| (level.clone(), text, material_model(level)));
        let mut model = drawn.2.clone();
        self.drawn = Some(drawn);
        for b in &mut model.boxes {
            b.selected = self.shell.selected.contains(&b.id.0);
        }
        for w in &mut model.wires {
            w.selected = self.shell.selected_wires.contains(&w.id);
        }
        model
    }
}

/// One row of a box: a port, or one part of it (NG-270).
struct Row {
    name: String,
    label: String,
    ty: PortType,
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

/// The ends of the level's wires on node `key`, facing `direction`.
fn ends<'a>(
    level: &'a GraphLevel,
    key: &'a NodeKey,
    direction: Direction,
) -> impl Iterator<Item = &'a PortRef> {
    let wires = level.graph.wires.iter();
    let ends = wires.map(move |w| match direction {
        Direction::Input => &w.to,
        Direction::Output => &w.from,
    });
    ends.filter(move |p| p.node == *key)
}

/// Whether input `name` of `n` is one the graph uses: wired, whole or in
/// parts, or given a value.
pub(crate) fn used(level: &GraphLevel, n: &Node, name: &str) -> bool {
    let set = |v: &OwnValue| v.set;
    let own = PortRef::new(n.key.clone(), name);
    level.values.get(&own).is_some_and(set)
        || ends(level, &n.key, Direction::Input).any(|p| p.port == name)
}

/// The rows `n` shows on one side: its ports in order, each followed by
/// the parts wires use. A node's inputs are those in use; a group's card
/// and its inside ends show every one, since they are its interface.
fn rows(level: &GraphLevel, n: &Node, direction: Direction) -> Vec<Row> {
    let whole_interface = n.kind == GROUP || (n.role == NodeRole::Locked && inside_group(level));
    let mut out = Vec::new();
    for p in n.ports.iter().filter(|p| p.direction == direction) {
        if direction == Direction::Input && !whole_interface && !used(level, n, &p.name) {
            continue;
        }
        out.push(Row {
            name: p.name.clone(),
            label: p.label.clone(),
            ty: p.ty.clone(),
        });
        let parts: BTreeSet<&str> = ends(level, &n.key, direction)
            .filter(|e| e.port == p.name)
            .filter_map(|e| e.component.as_deref())
            .collect();
        // In the vector's own order: r g b a, x y z w.
        let order = |part: &&str| "rgbaxyzw".find(*part).unwrap_or(usize::MAX);
        let mut parts: Vec<&str> = parts.into_iter().collect();
        parts.sort_by_key(order);
        out.extend(parts.into_iter().map(|part| Row {
            name: format!("{}.{part}", p.name),
            label: format!("{PART_INDENT}{part}"),
            ty: PortType::Number,
        }));
    }
    out
}

/// Whether `level` is a group's inside.
fn inside_group(level: &GraphLevel) -> bool {
    level.graph.level.starts_with(mtlx_graph::GROUP_DOMAIN)
}

fn box_height(level: &GraphLevel, n: &Node) -> f32 {
    let count = |d| rows(level, n, d).len();
    let most = count(Direction::Input).max(count(Direction::Output));
    HEADER_H + ROW_H * most.max(1) as f32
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

/// Where each node sits: where the graph puts it; a group's two ends on
/// either side of what it holds; any other node in columns by its distance
/// from the end, below the placed ones.
fn places(level: &GraphLevel) -> Vec<Pos2> {
    let nodes = &level.graph.nodes;
    let heights: Vec<f32> = nodes.iter().map(|n| box_height(level, n)).collect();
    let mut at: Vec<Option<Pos2>> = nodes
        .iter()
        .map(|n| level.places.get(&n.key))
        .map(|p| p.map(|[x, y]| Pos2::new(*x as f32, *y as f32)))
        .collect();
    let is_end = |n: &Node| inside_group(level) && n.role == NodeRole::Locked;
    let bounds = |at: &[Option<Pos2>]| {
        let mut all = Rect::NOTHING;
        for (p, h) in at.iter().zip(&heights) {
            if let Some(p) = p {
                all = all.union(Rect::from_min_size(*p, egui::vec2(NODE_W, *h)));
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
    for i in left {
        let d = depth[i];
        let x = (deepest - d) as f32 * (NODE_W + GAP_X);
        at[i] = Some(origin + egui::vec2(x, below[d]));
        below[d] += heights[i] + GAP_Y;
    }
    let held = bounds(&at).unwrap_or(Rect::from_min_size(Pos2::ZERO, egui::Vec2::ZERO));
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| is_end(n)) {
        let y = held.center().y - heights[i] / 2.;
        let x = if n.key.to_string() == INPUT_KEY {
            held.left() - GAP_X - NODE_W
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
            side,
            y: HEADER_H + ROW_H * (k as f32 + 0.5),
            colour,
            shape,
            drag: PortDrag::Refuse(VIEW_ONLY.to_owned()),
            declared: true,
            ..Port::default()
        }
    })
}

/// Whether the graph stops at `key`: it is broken, or named in a problem.
fn stops_at(level: &GraphLevel, key: &NodeKey) -> bool {
    level.broken.contains_key(key) || level.problems.iter().any(|p| p.node.as_ref() == Some(key))
}

fn node_box(level: &GraphLevel, n: &Node, at: Pos2) -> CanvasBox {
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
    let ins = ports(rows(level, n, Direction::Input), Side::Input);
    let outs = ports(rows(level, n, Direction::Output), Side::Output);
    CanvasBox {
        display: Default::default(),
        raised: false,
        banks: None,
        resize_min: None,
        value_w: 0.,
        id: BoxId::new(n.key.to_string()),
        rect: [at.x, at.y, NODE_W, box_height(level, n)],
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
fn material_model(level: &GraphLevel) -> CanvasModel {
    let boxes: Vec<CanvasBox> = (level.graph.nodes.iter().zip(places(level)))
        .map(|(n, at)| node_box(level, n, at))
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
            w.level = MaterialLevel::fresh(&w.level.shell, at);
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
                w.level = MaterialLevel::fresh(&w.level.shell, top.to_string());
                mtlx_graph::build(tree, &top)?
            }
            other => other?,
        };
        let level = Arc::new(level);
        w.level.read = stored.map(|g| (g.clone(), level.clone()));
        Ok(level)
    }
}
