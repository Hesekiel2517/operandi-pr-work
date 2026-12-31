//! Whether a new rig wire would close a loop, and through which nodes
//! (NG-32, NG-185): asked while a wire is being drawn, so it can be
//! refused before anything changes. The commands keep their own check
//! (`rig_eval::would_loop`, RG-02).
use super::rig_eval::{channel_piece, inputs, output};
use super::rig_port_types::TRANSFORM_GROUPS;
use crate::Scene;
use crate::animation::ChannelKey;
use std::collections::{HashMap, VecDeque};

/// A place values pass through: an item's channel, or a modifier.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Stop {
    Channel(ChannelKey),
    Piece(u64),
}

/// The stop a node's port is: `item:3` + `pos.X`, or `piece:7` + any port.
fn stop(node: &str, port: &str) -> Option<Stop> {
    let id = |prefix: &str| node.strip_prefix(prefix)?.parse::<u64>().ok();
    match id("item:") {
        Some(item) => Some(Stop::Channel(ChannelKey::new(item, port))),
        None => id("piece:").map(Stop::Piece),
    }
}

fn name(scene: &Scene, stop: &Stop) -> String {
    match stop {
        Stop::Channel(k) => {
            let item = scene.item(k.item);
            let item = item.map_or_else(|| format!("item {}", k.item), |i| i.name.clone());
            format!("{item} {}", k.channel)
        }
        Stop::Piece(id) => {
            let piece = scene.animation.rig.piece(*id);
            piece.map_or_else(|| format!("piece {id}"), super::rig_list::name)
        }
    }
}

/// Where each stop's value goes, through the enabled links and modifiers.
fn feeds(scene: &Scene) -> HashMap<Stop, Vec<Stop>> {
    let mut feeds: HashMap<Stop, Vec<Stop>> = HashMap::new();
    let pieces = scene.animation.rig.pieces.iter();
    for p in pieces.filter(|p| channel_piece(p) && p.flag("enable")) {
        for k in inputs(p) {
            let from = Stop::Channel(k);
            feeds.entry(from).or_default().push(Stop::Piece(p.id));
        }
        if let Some(out) = output(p) {
            let to = Stop::Channel(out);
            feeds.entry(Stop::Piece(p.id)).or_default().push(to);
        }
    }
    feeds
}

/// Why a wire from output `from` into input `to` (each a node key and a
/// port) would make a loop, naming what it runs through. The wires it
/// would replace don't matter: they end where this one does.
pub fn refusal(scene: &Scene, from: (&str, &str), to: (&str, &str)) -> Option<String> {
    Loops::new(scene).refusal(from, to)
}

/// The scene's wiring, to ask [`refusal`] about many wires at once.
pub struct Loops<'a> {
    scene: &'a Scene,
    feeds: HashMap<Stop, Vec<Stop>>,
}

impl<'a> Loops<'a> {
    pub fn new(scene: &'a Scene) -> Self {
        let feeds = feeds(scene);
        Self { scene, feeds }
    }

    /// As the free [`refusal`]. A whole vector's wire is its parts'.
    pub fn refusal(&self, from: (&str, &str), to: (&str, &str)) -> Option<String> {
        let whole = |port: &str| TRANSFORM_GROUPS.contains(&port);
        if whole(from.1) && whole(to.1) {
            return ["X", "Y", "Z"].iter().find_map(|part| {
                let port = |p: &str| format!("{p}.{part}");
                let (a, b) = (stop(from.0, &port(from.1))?, stop(to.0, &port(to.1))?);
                way_round(self.scene, &self.feeds, a, b)
            });
        }
        let (from, to) = (stop(from.0, from.1)?, stop(to.0, to.1)?);
        way_round(self.scene, &self.feeds, from, to)
    }
}

/// The way from input `to` round to output `from`, in words.
fn way_round(
    scene: &Scene,
    feeds: &HashMap<Stop, Vec<Stop>>,
    from: Stop,
    to: Stop,
) -> Option<String> {
    // The shortest way from the input round to the output.
    let mut came: HashMap<Stop, Option<Stop>> = HashMap::from([(to.clone(), None)]);
    let mut next = VecDeque::from([to]);
    while let Some(at) = next.pop_front() {
        if at == from {
            let mut path = vec![at];
            while let Some(Some(before)) = came.get(&path[path.len() - 1]) {
                path.push(before.clone());
            }
            let link = |s: &&Stop| match s {
                // A link is a wire on the canvas, not a node.
                Stop::Piece(id) => {
                    (scene.animation.rig.piece(*id)).is_none_or(|p| p.kind != "link")
                }
                Stop::Channel(_) => true,
            };
            let names: Vec<String> = (path.iter().rev().filter(link))
                .map(|s| name(scene, s))
                .collect();
            return Some(format!(
                "This would make a loop through {}",
                names.join(", ")
            ));
        }
        for to in feeds.get(&at).into_iter().flatten() {
            if !came.contains_key(to) {
                came.insert(to.clone(), Some(at.clone()));
                next.push_back(to.clone());
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "wire_loops_tests.rs"]
mod tests;
