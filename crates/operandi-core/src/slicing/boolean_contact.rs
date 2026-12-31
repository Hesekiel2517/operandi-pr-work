//! Does a closed surface run through itself, or does it only touch itself?
//! (booleans/BOOLEANS.md BOOL-21.)
//!
//! Cuts on a grid soon leave a solid whose corner or edge rests on another of
//! its own sides. That is still a sound solid, and the engines take it, but
//! the exact test for crossing triangles counts touching as crossing. So a
//! pair of triangles that crosses clearly settles it, and anything closer
//! than that is looked at from the outside: round every point of a sound
//! solid the surface winds once (inside) or not at all (outside).
use crate::boolean::{Tri, bbox, orient};
use glam::DVec3;
use rayon::prelude::*;
use std::collections::HashSet;
use std::ops::ControlFlow;

/// How deep one triangle must reach through another to cross it clearly, as
/// a share of the solid's size: a little more than a rebuilt cut's points
/// may be moved by (`boolean_with`'s tolerance).
const CLEAR_SHARE: f64 = 1e-8;
/// How far round a contact to look, as a share of the solid's size.
const LOOK_SHARE: f64 = 1e-6;
/// How many places to look at round one contact. The thinnest overlap of
/// solids on one grid is an eighth of a turn, which holds four of them.
const LOOKS: usize = 32;
/// More contacts than this aren't looked at one by one.
const MOST_CONTACTS: usize = 50_000;
/// The most triangles in one leaf of the tree.
const LEAF: usize = 4;

/// Two triangles that show `m` running through itself (triangles sharing a
/// corner aren't compared).
pub(crate) fn passes_through_itself(m: &Tri) -> Option<(usize, usize)> {
    let tree = TriTree::new(m);
    let (lo, hi) = bbox(&m.pos);
    let size = (hi - lo).length();
    let clear = size * CLEAR_SHARE;
    // Each triangle's clear crossing, or its contacts.
    let met: Vec<(usize, usize, Meeting)> = (0..m.tris.len())
        .into_par_iter()
        .flat_map_iter(|i| {
            let mut found = Vec::new();
            tree.near(m, i, |j| {
                if j > i {
                    found.extend(meeting(m, i, j, clear).map(|kind| (i, j, kind)));
                }
            });
            found
        })
        .collect();
    if let Some(&(i, j, _)) = met.iter().find(|(_, _, kind)| *kind == Meeting::Cross) {
        return Some((i, j));
    }
    let look = size * LOOK_SHARE;
    let mut seen = HashSet::new();
    let contacts: Vec<(usize, usize, DVec3)> = (met.into_iter())
        .filter_map(|(i, j, kind)| match kind {
            Meeting::Touch(at) => Some((i, j, at)),
            Meeting::Cross => None,
        })
        .filter(|(_, _, at)| seen.insert((*at / look).round().as_i64vec3().to_array()))
        .collect();
    if contacts.len() > MOST_CONTACTS {
        return contacts.first().map(|&(i, j, _)| (i, j));
    }
    let reach = 2. * size;
    contacts
        .into_par_iter()
        .find_first(|&(_, _, at)| {
            (0..LOOKS).any(|k| {
                let from = at + look * direction(k, LOOKS);
                !matches!(tree.turns(m, from, reach), Some(0 | 1))
            })
        })
        .map(|(i, j, _)| (i, j))
}

/// How two triangles that share no corner meet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Meeting {
    /// One reaches clearly through the other.
    Cross,
    /// They meet here, by less than that or only at a border.
    Touch(DVec3),
}

fn meeting(m: &Tri, i: usize, j: usize, clear: f64) -> Option<Meeting> {
    let (ti, tj) = (m.tris[i], m.tris[j]);
    if ti.iter().any(|v| tj.contains(v)) {
        return None;
    }
    let (a, b) = (ti.map(|v| m.pos[v as usize]), tj.map(|v| m.pos[v as usize]));
    let mut touch = None;
    for (edges, t) in [(a, b), (b, a)] {
        for k in 0..3 {
            match pierces(edges[k], edges[(k + 1) % 3], t, clear) {
                Some(Meeting::Cross) => return Some(Meeting::Cross),
                Some(found) => touch = Some(found),
                None => {}
            }
        }
    }
    touch
}

/// Segment pq against triangle abc, touching included. Exact predicates say
/// whether they meet; how deep they do needs no more than rounding.
fn pierces(p: DVec3, q: DVec3, [a, b, c]: [DVec3; 3], clear: f64) -> Option<Meeting> {
    let (s1, s2) = (orient(a, b, c, p), orient(a, b, c, q));
    if (s1 == 0. && s2 == 0.) || (s1 > 0. && s2 > 0.) || (s1 < 0. && s2 < 0.) {
        return None;
    }
    let o = [orient(p, q, a, b), orient(p, q, b, c), orient(p, q, c, a)];
    if !(o.iter().all(|&o| o >= 0.) || o.iter().all(|&o| o <= 0.)) {
        return None;
    }
    let at = p + (q - p) * (s1 / (s1 - s2));
    let normal = (b - a).cross(c - a).normalize_or_zero();
    let deep = (p - a).dot(normal).abs() > clear && (q - a).dot(normal).abs() > clear;
    let inside = [(a, b), (b, c), (c, a)].into_iter().all(|(from, to)| {
        let inward = normal.cross(to - from).normalize_or_zero();
        (at - from).dot(inward) > clear
    });
    Some(if deep && inside {
        Meeting::Cross
    } else {
        Meeting::Touch(at)
    })
}

/// Direction `k` of `n` spread evenly over the sphere (a golden-angle
/// spiral), none of them along an axis.
fn direction(k: usize, n: usize) -> DVec3 {
    let turn = std::f64::consts::PI * (3. - 5f64.sqrt());
    let y = 1. - (2 * k + 1) as f64 / n as f64;
    let r = (1. - y * y).sqrt();
    let a = turn * k as f64 + 0.37;
    DVec3::new(r * a.cos(), y, r * a.sin())
}

/// Boxes round ever smaller groups of a surface's triangles.
struct TriTree {
    nodes: Vec<Node>,
    /// The triangles, each leaf's together.
    order: Vec<u32>,
    boxes: Vec<(DVec3, DVec3)>,
}

struct Node {
    lo: DVec3,
    hi: DVec3,
    /// A leaf's stretch of `order`, or the two nodes below.
    below: Below,
}

enum Below {
    Triangles(std::ops::Range<usize>),
    Nodes(usize, usize),
}

impl TriTree {
    fn new(m: &Tri) -> Self {
        let boxes: Vec<(DVec3, DVec3)> = (m.tris.iter())
            .map(|t| bbox(&t.map(|i| m.pos[i as usize])))
            .collect();
        let mut tree = Self {
            nodes: Vec::with_capacity(m.tris.len()),
            order: (0..m.tris.len() as u32).collect(),
            boxes,
        };
        if !m.tris.is_empty() {
            tree.split(0..m.tris.len());
        }
        tree
    }

    /// The node for this stretch of `order`, halved along its longest side.
    fn split(&mut self, range: std::ops::Range<usize>) -> usize {
        let (lo, hi) = (self.order[range.clone()].iter())
            .map(|&t| self.boxes[t as usize])
            .fold(
                (DVec3::INFINITY, DVec3::NEG_INFINITY),
                |(lo, hi), (a, b)| (lo.min(a), hi.max(b)),
            );
        let at = self.nodes.len();
        self.nodes.push(Node {
            lo,
            hi,
            below: Below::Triangles(range.clone()),
        });
        if range.len() > LEAF {
            let side = hi - lo;
            let axis = (0..3)
                .max_by(|&a, &b| side[a].total_cmp(&side[b]))
                .unwrap_or(0);
            let middle = range.len() / 2;
            let boxes = &self.boxes;
            let place = |t: u32| boxes[t as usize].0[axis] + boxes[t as usize].1[axis];
            self.order[range.clone()].select_nth_unstable_by(middle, |&a, &b| {
                place(a).total_cmp(&place(b)).then(a.cmp(&b))
            });
            let middle = range.start + middle;
            let left = self.split(range.start..middle);
            let right = self.split(middle..range.end);
            self.nodes[at].below = Below::Nodes(left, right);
        }
        at
    }

    /// Calls `visit` with every triangle in a leaf whose box passes `reached`,
    /// until it breaks.
    fn walk(
        &self,
        reached: impl Fn(DVec3, DVec3) -> bool,
        mut visit: impl FnMut(usize) -> ControlFlow<()>,
    ) {
        let mut open = Vec::with_capacity(64);
        open.extend((!self.nodes.is_empty()).then_some(0));
        while let Some(n) = open.pop() {
            let node = &self.nodes[n];
            if !reached(node.lo, node.hi) {
                continue;
            }
            match &node.below {
                Below::Nodes(a, b) => open.extend([*b, *a]),
                Below::Triangles(range) => {
                    for &t in &self.order[range.clone()] {
                        if visit(t as usize).is_break() {
                            return;
                        }
                    }
                }
            }
        }
    }

    /// The triangles whose boxes meet triangle `i`'s.
    fn near(&self, m: &Tri, i: usize, mut visit: impl FnMut(usize)) {
        debug_assert_eq!(m.tris.len(), self.boxes.len());
        let (lo, hi) = self.boxes[i];
        let meets = |a: DVec3, b: DVec3| a.cmple(hi).all() && lo.cmple(b).all();
        self.walk(meets, |j| {
            let (a, b) = self.boxes[j];
            if meets(a, b) {
                visit(j);
            }
            ControlFlow::Continue(())
        });
    }

    /// How often the closed surface winds round `from`, counted along a line
    /// that leaves it (`reach` is longer than the surface). `None` when every
    /// line tried runs into an edge.
    fn turns(&self, m: &Tri, from: DVec3, reach: f64) -> Option<i32> {
        /// Lines to try; one hits an edge only by bad luck.
        const TRIES: usize = 7;
        (0..TRIES).find_map(|k| {
            let to = from + direction(k, TRIES) * reach;
            let (lo, hi) = (from.min(to), from.max(to));
            let step = to - from;
            let reached = |a: DVec3, b: DVec3| {
                if !(a.cmple(hi).all() && lo.cmple(b).all()) {
                    return false;
                }
                let (near, far) = ((a - from) / step, (b - from) / step);
                let (enter, leave) = (near.min(far), near.max(far));
                // A little room for rounding.
                enter.max_element() <= leave.min_element() + 1e-9
            };
            let mut turns = 0;
            let mut clean = true;
            self.walk(reached, |t| {
                let [a, b, c] = m.tris[t].map(|v| m.pos[v as usize]);
                let (s1, s2) = (orient(a, b, c, from), orient(a, b, c, to));
                if (s1 > 0. && s2 > 0.) || (s1 < 0. && s2 < 0.) {
                    return ControlFlow::Continue(());
                }
                let o = [
                    orient(from, to, a, b),
                    orient(from, to, b, c),
                    orient(from, to, c, a),
                ];
                if o.iter().any(|&o| o > 0.) && o.iter().any(|&o| o < 0.) {
                    return ControlFlow::Continue(());
                }
                if s1 == 0. || s2 == 0. || o.contains(&0.) {
                    clean = false;
                    return ControlFlow::Break(());
                }
                // Leaving through a side that faces along the line.
                turns += if (b - a).cross(c - a).dot(step) > 0. {
                    1
                } else {
                    -1
                };
                ControlFlow::Continue(())
            });
            clean.then_some(turns)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mesh;

    fn solid(blocks: &[(DVec3, DVec3)]) -> Tri {
        let mut out = Tri::default();
        for &(lo, hi) in blocks {
            let m = Mesh::box_mesh((lo + hi) * 0.5, hi - lo, 0).unwrap();
            let first = out.pos.len() as u32;
            out.pos.extend(&m.vertices);
            for f in m.faces.iter() {
                let v = &f.vertices;
                for i in 1..v.len() - 1 {
                    out.tris.push([v[0], v[i], v[i + 1]].map(|v| v + first));
                    out.owner.push(0);
                }
            }
        }
        out
    }
    fn block(lo: [f64; 3], hi: [f64; 3]) -> (DVec3, DVec3) {
        (lo.into(), hi.into())
    }

    #[test]
    fn touching_is_not_crossing() {
        let a = block([0.; 3], [2.; 3]);
        for (name, b) in [
            ("side", block([2., 0., 0.], [4., 2., 2.])),
            ("part of a side", block([2., 0.5, 0.5], [3., 1., 1.])),
            ("edge", block([2., 2., 0.], [4., 4., 2.])),
            ("corner", block([2.; 3], [3.; 3])),
            ("apart", block([3.; 3], [4.; 3])),
        ] {
            assert_eq!(passes_through_itself(&solid(&[a, b])), None, "{name}");
        }
    }

    #[test]
    fn overlaps_are_found_however_the_sides_line_up() {
        let a = block([0.; 3], [2.; 3]);
        for (name, b) in [
            ("corner", block([1.; 3], [3.; 3])),
            ("three shared planes", block([1., 0., 0.], [3., 2., 2.])),
            ("two shared planes", block([1., 0., 0.], [3., 2., 1.])),
            ("the same place", a),
            ("thin", block([1.999, 0., 0.], [3., 2., 2.])),
        ] {
            assert!(passes_through_itself(&solid(&[a, b])).is_some(), "{name}");
        }
    }
}
