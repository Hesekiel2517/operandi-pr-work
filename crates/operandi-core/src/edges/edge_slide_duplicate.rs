//! Slide's Duplicate option (SL-05, measured 2026-12-02): the selected
//! edges stay where they are and a copy of them slides instead, joined to
//! the original by a strip of new polygons, so the result is an inserted
//! loop. Each slid point becomes a new point cut into its rail at the slid
//! position, and every polygon beside the selected edges on the slide side
//! is split between its two new points. Neighbours that share a rail take
//! the new point too (an open chain's end leaves a 5-sided polygon).
//! Segments adds that many more rows, evenly spaced between the original
//! and the copy. The copy's edges join the selection.
//!
//! At exactly 100 % in Radial mode the copy lands on the neighbouring loop
//! and merges into it: nothing is added and the neighbour's edges join the
//! selection. Past 100 % (or a mix) isn't measured and is refused.
use super::edge_slide::{Rails, SlideExtras, SlideMove};
use crate::topology::edge_key;
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// How close to a rail's ends a copy may land (a share of the rail).
const END_GAP: f64 = 1e-6;
/// How close to 100 % counts as landing on the neighbour (as ES-04).
const FULL: f64 = 1e-9;

/// Slide a copy of `selected` by `moves`, leaving the originals. Returns
/// the mesh and the selection after.
pub(crate) fn duplicate_slide(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    rails: &Rails,
    moves: &[SlideMove],
    extras: &SlideExtras,
) -> Result<(Mesh, Vec<(u32, u32)>)> {
    let full = moves
        .iter()
        .filter(|m| (m.fraction - 1.).abs() <= FULL)
        .count();
    if !extras.linear && !moves.is_empty() && full == moves.len() {
        return Ok((mesh.clone(), merged_selection(mesh, selected, rails, moves)));
    }
    if full > 0
        || moves
            .iter()
            .any(|m| !(END_GAP..=1. - END_GAP).contains(&m.fraction))
    {
        return Err("Duplicate slides a copy between 0% and 100% of each edge".into());
    }
    let mut target: BTreeMap<u32, u32> = moves.iter().map(|m| (m.point, m.target)).collect();
    let mut faces = strip_faces(mesh, rails, &target)?;
    let rows = extras.segments + 1;
    let mut out = mesh.clone();
    let mut copy = Vec::new();
    // The copy first, then each row between it and the original, nearest
    // the copy first: row j sits at j / rows of the slide.
    for j in (1..=rows).rev() {
        let mut cut_of: BTreeMap<u32, usize> = BTreeMap::new();
        let mut cuts: Vec<(u32, u32, f64, Option<DVec3>)> = Vec::with_capacity(moves.len());
        for m in moves {
            let share = f64::from(j) / f64::from(rows);
            let at = extras.position(mesh, m.point, m.target, m.fraction * share);
            // Along the current rail, which ends at the previous row.
            let t = if j == rows {
                m.fraction
            } else {
                f64::from(j) / f64::from(j + 1)
            };
            cut_of.insert(m.point, cuts.len());
            cuts.push((m.point, target[&m.point], t, Some(at)));
        }
        let splits: Vec<(usize, [usize; 2])> = faces
            .iter()
            .map(|&((u, w), face)| (face, [cut_of[&u], cut_of[&w]]))
            .collect();
        let (next, points) = super::edge_insert::cut_rails(&out, &cuts, &splits)?;
        let row: Vec<(u32, u32)> = faces
            .iter()
            .map(|&((u, w), _)| edge_key(points[cut_of[&u]], points[cut_of[&w]]))
            .collect();
        if j == rows {
            copy = row;
        }
        out = next;
        for (&v, &i) in &cut_of {
            target.insert(v, points[i]);
        }
        faces = strip_faces(&out, rails, &target)?;
    }
    out.validate()
        .map_err(|e| format!("Duplicate produced an invalid mesh ({e}); reduce the amount"))?;
    let after: BTreeSet<(u32, u32)> = selected.iter().copied().chain(copy).collect();
    Ok((out, after.into_iter().collect()))
}

/// Duplicate at 100 %: the original stays selected and the neighbouring
/// loop (each selected edge's rail ends) joins it.
fn merged_selection(
    mesh: &Mesh,
    selected: &BTreeSet<(u32, u32)>,
    rails: &Rails,
    moves: &[SlideMove],
) -> Vec<(u32, u32)> {
    let target: BTreeMap<u32, u32> = moves.iter().map(|m| (m.point, m.target)).collect();
    let existing: BTreeSet<(u32, u32)> = mesh.edges().into_iter().collect();
    let neighbours = rails.directed.iter().filter_map(|&(u, w)| {
        let e = edge_key(*target.get(&u)?, *target.get(&w)?);
        existing.contains(&e).then_some(e)
    });
    let after: BTreeSet<(u32, u32)> = selected.iter().copied().chain(neighbours).collect();
    after.into_iter().collect()
}

/// Each selected edge with the polygon beside it that holds both of its
/// points' rails (to `target`), which is the polygon the copy splits.
fn strip_faces(
    mesh: &Mesh,
    rails: &Rails,
    target: &BTreeMap<u32, u32>,
) -> Result<Vec<((u32, u32), usize)>> {
    let mut out = Vec::with_capacity(rails.directed.len());
    let edge_faces = mesh.edge_faces();
    for &(u, w) in &rails.directed {
        let (Some(&tu), Some(&tw)) = (target.get(&u), target.get(&w)) else {
            return Err("Duplicate needs every selected point to slide".into());
        };
        let face = edge_faces
            .get(&edge_key(u, w))
            .into_iter()
            .flatten()
            .copied()
            .find(|&f| has_edge(mesh, f, u, tu) && has_edge(mesh, f, w, tw))
            .ok_or("Duplicate needs a strip of polygons beside the selected edges")?;
        out.push(((u, w), face));
    }
    Ok(out)
}

/// Whether polygon `face` has the edge `a`–`b`.
fn has_edge(mesh: &Mesh, face: usize, a: u32, b: u32) -> bool {
    let f = &mesh.faces[face].vertices;
    let n = f.len();
    (0..n).any(|i| edge_key(f[i], f[(i + 1) % n]) == edge_key(a, b))
}
