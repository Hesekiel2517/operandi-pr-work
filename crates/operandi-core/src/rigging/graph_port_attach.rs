//! Nodegraph port instances that follow their node (NG-189a; Sylvain,
//! 2026-12-13 and 2026-12-31). A receiving instance belongs to the node
//! whose output feeds it, a giving one to the node it feeds while that is
//! exactly one input. When the node moves, they keep their place beside
//! it. The canvas moves them live ([`owner`]); Arrange lays a node and its
//! instances out as one block ([`Blocks`]); a command that pushes nodes
//! moves them by the same amount ([`followers`]).

use crate::Scene;
use crate::rigging::graph_ports::{self, GraphPort, PortInstance};
use std::collections::BTreeMap;

/// The ring's outer radius, the name's size, the gap between them and an
/// average character's width, in page units: what a pin's box is made of.
pub const RING: f32 = 10.5;
pub const LABEL_SIZE: f32 = 12.;
pub const LABEL_GAP: f32 = 4.;
const CHAR_W: f32 = 7.;
/// The instance's height in a horizontal flow.
pub const PIN_H: f32 = 20.;
/// The least room Arrange leaves between a node and its instance.
const CLEAR: f32 = 24.;

type Places = BTreeMap<String, [f32; 2]>;
type Sizes = BTreeMap<String, [f32; 2]>;

/// A pin's page size: the ring beside its name in a horizontal flow, above
/// or below it in a vertical one, so the name never crosses the ring.
pub fn pin_size(name: &str, vertical: bool) -> [f32; 2] {
    let text = CHAR_W * name.chars().count() as f32;
    if vertical {
        // The dashed link starts at the label end of the box. Leave room
        // for the font's line height and a gap before that edge.
        [text.max(2. * RING), RING + LABEL_SIZE + 2. * LABEL_GAP]
    } else {
        [RING + LABEL_GAP + text, PIN_H]
    }
}

/// The node instance `i` of port `p` belongs to; `None` for one feeding
/// nothing or several inputs, which stays where it is.
pub fn owner<'a>(p: &'a GraphPort, i: &'a PortInstance) -> Option<&'a str> {
    if i.receiving {
        return Some(p.node.as_str()).filter(|n| !n.is_empty());
    }
    match i.feeds.as_slice() {
        [one] => one.split_once('|').map(|(node, _)| node),
        _ => None,
    }
}

/// An instance and the place it goes to: port, instance number, corner.
pub type Moved = (u64, usize, [f32; 2]);

/// Workspace `ws`'s instances that belong to a node: the port, the
/// instance's number, the instance and its node's key.
fn attached(
    scene: &Scene,
    ws: u64,
) -> impl Iterator<Item = (&GraphPort, usize, &PortInstance, &str)> {
    graph_ports::ports(scene).iter().flat_map(move |p| {
        let here = p.instances.iter().enumerate();
        here.filter(move |(_, i)| i.workspace == ws)
            .filter_map(move |(n, i)| Some((p, n, i, owner(p, i)?)))
    })
}

/// Where the instances of the nodes in `moves` (key, from, to) go when
/// each keeps its place beside its node.
pub fn followers(scene: &Scene, ws: u64, moves: &[(String, [f32; 2], [f32; 2])]) -> Vec<Moved> {
    attached(scene, ws)
        .filter_map(|(p, n, i, node)| {
            let (_, from, to) = moves.iter().find(|(k, ..)| k == node)?;
            let d = [to[0] - from[0], to[1] - from[1]];
            (d != [0., 0.]).then_some((p.id, n, [i.x + d[0], i.y + d[1]]))
        })
        .collect()
}

/// One instance in its node's block: its corner from the node's.
struct Inside {
    port: u64,
    instance: usize,
    node: String,
    rel: [f32; 2],
    size: [f32; 2],
}

/// The nodes of an Arrange with their instances, each one block (NG-189a).
pub(crate) struct Blocks {
    inside: Vec<Inside>,
    /// Each block's corner from its node's.
    corner: Places,
    size: Sizes,
}

impl Blocks {
    /// The blocks of the nodes at `places` that have instances on `ws`.
    /// `size` is a node's drawn size. Whatever its old place, a receiving
    /// instance ends up downstream of its node and a giving one upstream,
    /// so a node that grew doesn't cover it.
    pub(crate) fn new(
        scene: &Scene,
        ws: u64,
        places: &Places,
        size: &dyn Fn(&str) -> [f32; 2],
        vertical: bool,
    ) -> Self {
        let along = usize::from(vertical);
        let mut inside = vec![];
        let mut corner = Places::new();
        let mut far = Places::new();
        for (p, instance, i, node) in attached(scene, ws) {
            let Some(at) = places.get(node) else {
                continue;
            };
            let pin = pin_size(&p.name, vertical);
            let node_size = size(node);
            let mut rel = [i.x - at[0], i.y - at[1]];
            rel[along] = if i.receiving {
                rel[along].max(node_size[along] + CLEAR)
            } else {
                rel[along].min(-pin[along] - CLEAR)
            };
            let lo = corner.entry(node.to_owned()).or_insert([0., 0.]);
            let hi = far.entry(node.to_owned()).or_insert(node_size);
            for k in 0..2 {
                lo[k] = lo[k].min(rel[k]);
                hi[k] = hi[k].max(rel[k] + pin[k]);
            }
            inside.push(Inside {
                port: p.id,
                instance,
                node: node.to_owned(),
                rel,
                size: pin,
            });
        }
        let size = corner
            .iter()
            .map(|(k, lo)| {
                let hi = far[k];
                (k.clone(), [hi[0] - lo[0], hi[1] - lo[1]])
            })
            .collect();
        Self {
            inside,
            corner,
            size,
        }
    }

    /// `sizes` with each block's own.
    pub(crate) fn sizes(&self, sizes: &Sizes) -> Sizes {
        let mut out = sizes.clone();
        out.extend(self.size.clone());
        out
    }

    /// The nodes' `places` as their blocks' corners.
    pub(crate) fn corners(&self, places: &Places) -> Places {
        let mut out = places.clone();
        for (k, c) in &self.corner {
            if let Some(p) = out.get_mut(k) {
                *p = [p[0] + c[0], p[1] + c[1]];
            }
        }
        out
    }

    /// Turns the blocks' corners in `arranged` back into the nodes'.
    pub(crate) fn nodes(&self, arranged: &mut [(String, [f32; 2])]) {
        for (k, p) in arranged {
            if let Some(c) = self.corner.get(k) {
                *p = [p[0] - c[0], p[1] - c[1]];
            }
        }
    }

    /// Each instance's box (`[x, y, width, height]`) beside its node at
    /// `arranged`.
    pub(crate) fn instances(&self, arranged: &[(String, [f32; 2])]) -> Vec<(u64, usize, [f32; 4])> {
        self.inside
            .iter()
            .filter_map(|i| {
                let (_, at) = arranged.iter().find(|(k, _)| *k == i.node)?;
                let [w, h] = i.size;
                let rect = [at[0] + i.rel[0], at[1] + i.rel[1], w, h];
                Some((i.port, i.instance, rect))
            })
            .collect()
    }
}
