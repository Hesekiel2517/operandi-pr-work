//! Which polygon an Edge Bevel or Edge Chamfer strip copies its material,
//! part, sets and smoothing from (#2750).
//!
//! A strip lies between two polygons. Taking "the one on the left" of each
//! edge changes sides wherever a loop's point numbers wrap round, which left
//! one strip of a cylinder's rim in the cap's material. All strips of one
//! chain copy the same side here. UVs have measured rules of their own and
//! don't read this.
use crate::topology::edge_key;
use std::collections::{BTreeMap, BTreeSet};

/// One strip: its edge (lower point first), the polygon that runs along the
/// edge that way, and the one that runs along it the other way.
pub(crate) type Strip = (u32, u32, usize, usize);

/// The polygon each selected edge's strips copy, by the edge.
/// `next(v, other)` is the edge that carries on from `other`→`v`, by its far
/// point.
///
/// A chain copies the side with more polygons along it: the wall round a cap
/// that is one polygon. With as many on both sides it copies the one most of
/// its edges have on their left, and then its first edge's.
pub(crate) fn copied_polygons(
    strips: &[Strip],
    next: impl Fn(u32, u32) -> Option<u32>,
) -> BTreeMap<(u32, u32), usize> {
    let sides: BTreeMap<(u32, u32), (usize, usize)> = strips
        .iter()
        .map(|&(x, y, left, right)| ((x, y), (left, right)))
        .collect();
    let mut waiting: BTreeSet<(u32, u32)> = sides.keys().copied().collect();
    let mut copied = BTreeMap::new();
    while let Some((x, y)) = waiting.pop_first() {
        // Every edge of the chain, all running the same way.
        let mut chain = vec![(x, y)];
        let (mut from, mut at) = (x, y);
        while let Some(far) = next(at, from).filter(|&far| waiting.remove(&edge_key(at, far))) {
            chain.push((at, far));
            (from, at) = (at, far);
        }
        (from, at) = (y, x);
        while let Some(far) = next(at, from).filter(|&far| waiting.remove(&edge_key(at, far))) {
            chain.push((far, at));
            (from, at) = (at, far);
        }
        // The chain's own left and right at each edge.
        let across: Vec<(usize, usize)> = chain
            .iter()
            .map(|&(a, b)| {
                let (left, right) = sides[&edge_key(a, b)];
                if a < b { (left, right) } else { (right, left) }
            })
            .collect();
        let lefts: BTreeSet<usize> = across.iter().map(|s| s.0).collect();
        let rights: BTreeSet<usize> = across.iter().map(|s| s.1).collect();
        let upward = chain.iter().filter(|&&(a, b)| a < b).count();
        // The chain starts with its first edge running upward, so an even
        // split goes to the left.
        let takes_left = (lefts.len(), 2 * upward) >= (rights.len(), chain.len());
        for (&(a, b), &(left, right)) in chain.iter().zip(&across) {
            copied.insert(edge_key(a, b), if takes_left { left } else { right });
        }
    }
    copied
}
