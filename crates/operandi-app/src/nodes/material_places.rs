//! Where the nodes of a Node Material's graph sit on the Schematic
//! (NG-311b, NG-311d): where the graph says, as people left them, with room
//! made when a node has grown over its neighbour. Moving nodes:
//! `rigging/material_canvas.rs`.
use crate::nodes::material_level::{NODE_W, inside_group};
use eframe::egui::{self, Pos2, Rect, Vec2};
use operandi_core::nodes::graph_model::{Node, NodeKey, NodeRole};
use operandi_core::nodes::mtlx_graph::{GraphLevel, INPUT_KEY};
use std::collections::BTreeMap;

/// Between two columns, and two nodes of a column, the layout makes.
const GAP_X: f32 = 60.;
const GAP_Y: f32 = 30.;
/// Two placed nodes with less room than this between them, across and
/// down, get the room below. Nodes put closer than that room, but not this
/// close, stay as they were put.
const TIGHT: Vec2 = egui::vec2(16., 4.);
const ROOM: Vec2 = egui::vec2(40., 16.);

/// Whether `n` is one of a group's own two ends, which have no place of
/// their own.
pub(crate) fn is_end(level: &GraphLevel, n: &Node) -> bool {
    inside_group(level) && n.role == NodeRole::Locked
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

/// Whether two nodes with these left edges are in one column: one is under
/// the other rather than beside it.
fn one_column(a: f32, b: f32) -> bool {
    (a - b).abs() < NODE_W
}

/// Moves placed nodes that others have grown over: down in a column, then
/// right, with everything further right so that columns stay whole. A graph
/// where every node has room stays as it is.
fn make_room(at: &mut [Option<Pos2>], sizes: &[Vec2]) {
    let mut placed: Vec<(usize, Pos2)> = (at.iter().enumerate())
        .filter_map(|(i, p)| Some((i, (*p)?)))
        .collect();
    // Down: each node clears those above it in its column.
    placed.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.0.cmp(&b.0)));
    for k in 0..placed.len() {
        let (i, p) = placed[k];
        let above = placed[..k].iter().filter(|(_, o)| one_column(o.x, p.x));
        let y = above
            .map(|(o, q)| q.y + sizes[*o].y)
            .filter(|end| p.y < end + TIGHT.y)
            .fold(p.y, |y, end| y.max(end + ROOM.y));
        placed[k].1.y = y;
        at[i] = Some(placed[k].1);
    }
    // Right: each node clears those before it that share its height.
    placed.sort_by(|a, b| a.1.x.total_cmp(&b.1.x).then(a.0.cmp(&b.0)));
    let mut by = 0_f32;
    // Where each node passed ends now, across, and its span down.
    let mut ends: Vec<(f32, f32, [f32; 2])> = Vec::with_capacity(placed.len());
    for &(i, p) in &placed {
        let span = [p.y, p.y + sizes[i].y];
        for (left, end, other) in &ends {
            let level = span[0] < other[1] + TIGHT.y && other[0] < span[1] + TIGHT.y;
            if level && !one_column(*left, p.x) && p.x + by < end + TIGHT.x {
                by = end + ROOM.x - p.x;
            }
        }
        ends.push((p.x, p.x + by + sizes[i].x, span));
        at[i] = Some(egui::pos2(p.x + by, p.y));
    }
}

/// Where each node sits: where the graph puts it; a group's two ends on
/// either side of what it holds; any other node in columns by its distance
/// from the end, below the placed ones.
pub(crate) fn places(level: &GraphLevel, sizes: &[Vec2]) -> Vec<Pos2> {
    let nodes = &level.graph.nodes;
    let mut at: Vec<Option<Pos2>> = nodes
        .iter()
        .map(|n| level.places.get(&n.key))
        .map(|p| p.map(|[x, y]| Pos2::new(*x as f32, *y as f32)))
        .collect();
    make_room(&mut at, sizes);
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
    let free = |i: &usize| at[*i].is_none() && !is_end(level, &nodes[*i]);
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
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| is_end(level, n)) {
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

#[cfg(test)]
#[path = "material_places_tests.rs"]
mod tests;
