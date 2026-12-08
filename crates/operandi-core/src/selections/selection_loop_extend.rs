//! Add Next Loop / Add Previous Loop (GitHub #886, provisional:
//! SEL-Q-LOOP-02). They grow and shrink a band of parallel loops around
//! the first selected loop, one loop per press (Sylvain, 2026-12-08):
//!
//! - Add Next adds the next loop out on the Next side of the first loop;
//!   Add Previous the same on the Previous side.
//! - Once the band has grown on one side, the other key takes back that
//!   side's loops, outermost first, until the first loop is alone again;
//!   pressed again, it grows its own side.
//!
//! Each side is read from the selection itself: stepping out from the
//! first loop, the loops already wholly selected on that side are its
//! stack.
//!
//! Polygons step with Next / Previous Loop's own rule
//! (`selection_neighbour_loop::polygons`), which keeps moving away when
//! repeated. Edges can't: plain Next and Previous both cross the same
//! polygon. Here the Next side starts across the polygon whose winding
//! runs along the first selected edge from its lower to its higher point
//! (the one plain Next crosses) and the Previous side across the other
//! one, each then crossing quads away from the first loop. Points aren't
//! covered yet.
use crate::selection_neighbour_loop as neighbour;
use crate::topology_cache::PointFaces;
use crate::{Mesh, Mode, Result, Scene, SelectionOperation};
use std::collections::HashSet;
use std::hash::Hash;

const NEEDS_POLYGON_LOOP: &str =
    "Add Next/Previous Loop needs a polygon loop selected (use Loop first)";
const NEEDS_EDGE: &str = "Add Next/Previous Loop needs an edge loop selected (use Loop first)";
const SIDE_FULL: &str = "Every loop on that side is already selected";
const NOT_QUAD: &str =
    "Add Next/Previous Loop stops at a pole: the polygon beside this loop isn't a quad";

/// One side of the band, stepping out from the first loop.
struct Side<T> {
    /// The loops on this side already wholly selected, innermost first.
    stacked: Vec<Vec<T>>,
    /// The unselected part of the first loop beyond them, or why there is
    /// none (an open border, a pole, every loop already selected).
    beyond: Result<Vec<T>>,
}

impl Scene {
    /// Add Next Loop (`next`) or Add Previous Loop on the active mesh, in
    /// Polygons or Edges mode: takes back the other side's outermost loop
    /// when that side has grown, else adds this side's next loop after the
    /// selection, in loop order. A refusal leaves the selection as it was.
    pub(crate) fn add_neighbour_loop(&mut self, next: bool) -> Result<()> {
        match self.selection.mode {
            Mode::Polygon => {
                let picked = self.selection.faces.to_vec();
                let [this, other] = [next, !next].map(|side| self.polygon_side(&picked, side));
                self.selection.faces = step_band(picked, this?, other?)?.into();
            }
            Mode::Edge => {
                let picked = self.selection.edges.to_vec();
                let [this, other] = [next, !next].map(|side| self.edge_side(&picked, side));
                self.selection.edges = step_band(picked, this?, other?)?.into();
            }
            _ => return Err("Add Next/Previous Loop works on polygon and edge loops".into()),
        }
        Ok(())
    }

    /// The polygon band's `next` (or Previous) side.
    fn polygon_side(&self, picked: &[u32], next: bool) -> Result<Side<u32>> {
        let [first, second, ..] = picked[..] else {
            return Err(NEEDS_POLYGON_LOOP.into());
        };
        let selected: HashSet<u32> = picked.iter().copied().collect();
        // The first loop: the loop through the first two picks, kept to
        // the selected polygons in pick order, so it steps exactly as
        // plain Next / Previous Loop would from it.
        let mut probe = self.clone();
        probe.selection.faces = vec![first, second].into();
        probe
            .selection_operation(SelectionOperation::Loop)
            .map_err(|_| NEEDS_POLYGON_LOOP)?;
        let on_loop: HashSet<u32> = probe.selection.faces.iter().copied().collect();
        let seed: Vec<usize> = picked
            .iter()
            .filter(|f| on_loop.contains(f))
            .map(|&f| f as usize)
            .collect();
        let mesh = &self.active().ok_or("Select a visible mesh")?.mesh;
        let mut stacked = Vec::new();
        let mut current = seed.clone();
        // The first loop and the loops stacked so far: a step at an open
        // border bounces back (Next / Previous Loop's rule), onto one of
        // them, which ends the side.
        let mut passed: HashSet<usize> = seed.iter().copied().collect();
        // Each step moves one loop further out; a band can't hold more
        // loops than the mesh has polygons.
        for _ in 0..=mesh.faces.len() {
            let stepped = match neighbour::polygons(mesh, &current, next) {
                Ok(stepped) => stepped,
                Err(e) => {
                    return Ok(Side {
                        stacked,
                        beyond: Err(e),
                    });
                }
            };
            let as_tags: Vec<u32> = stepped.iter().map(|&f| f as u32).collect();
            if stepped.iter().all(|f| passed.contains(f)) {
                break;
            }
            if !as_tags.iter().all(|f| selected.contains(f)) {
                let beyond = as_tags.into_iter().filter(|f| !selected.contains(f));
                return Ok(Side {
                    stacked,
                    beyond: Ok(beyond.collect()),
                });
            }
            passed.extend(stepped.iter().copied());
            stacked.push(as_tags);
            current = stepped;
        }
        Ok(Side {
            stacked,
            beyond: Err(SIDE_FULL.into()),
        })
    }

    /// The edge band's `next` (or Previous) side.
    fn edge_side(&self, picked: &[(u32, u32)], next: bool) -> Result<Side<(u32, u32)>> {
        let &seed = picked.first().ok_or(NEEDS_EDGE)?;
        let selected: HashSet<(u32, u32)> = picked.iter().copied().collect();
        let mesh = &self.active().ok_or("Select a visible mesh")?.mesh;
        let faces = mesh.point_faces();
        let mut face = start_face(mesh, &faces, seed, next)?;
        let mut edge = seed;
        let mut stacked = Vec::new();
        // One probe, reused for every loop walked.
        let mut probe = self.clone();
        for _ in 0..=mesh.faces.len() {
            let opposite = match opposite_edge(mesh, face, edge) {
                Ok(opposite) => opposite,
                Err(e) => {
                    return Ok(Side {
                        stacked,
                        beyond: Err(e),
                    });
                }
            };
            if opposite == seed {
                break;
            }
            probe.selection.edges = vec![opposite].into();
            let walked: Vec<(u32, u32)> = match probe.selection_operation(SelectionOperation::Loop)
            {
                Ok(()) => probe.selection.edges.to_vec(),
                Err(_) => vec![opposite],
            };
            if !walked.iter().all(|e| selected.contains(e)) {
                let beyond = walked.into_iter().filter(|e| !selected.contains(e));
                return Ok(Side {
                    stacked,
                    beyond: Ok(beyond.collect()),
                });
            }
            stacked.push(walked);
            let Some(further) = faces_on(mesh, &faces, opposite)
                .into_iter()
                .find(|&f| f != face)
            else {
                break;
            };
            (edge, face) = (opposite, further);
        }
        Ok(Side {
            stacked,
            beyond: Err(SIDE_FULL.into()),
        })
    }
}

/// The selection after one press: without the `other` side's outermost
/// loop when that side has grown, else with `this` side's next loop added.
fn step_band<T: Copy + Eq + Hash>(picked: Vec<T>, this: Side<T>, other: Side<T>) -> Result<Vec<T>> {
    if let Some(outer) = other.stacked.last() {
        let outer: HashSet<T> = outer.iter().copied().collect();
        return Ok(picked.into_iter().filter(|c| !outer.contains(c)).collect());
    }
    let mut grown = picked;
    grown.extend(this.beyond?);
    Ok(grown)
}

/// The polygons using edge `(lo, hi)`.
fn faces_on(mesh: &Mesh, faces: &PointFaces, edge: (u32, u32)) -> Vec<usize> {
    faces
        .of(edge.0)
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| side_of(&mesh.faces[f].vertices, edge).is_some())
        .collect()
}

/// Index of edge `(lo, hi)` among `face`'s sides (point, next point).
fn side_of(face: &[u32], edge: (u32, u32)) -> Option<usize> {
    let n = face.len();
    (0..n).find(|&k| {
        let (a, b) = (face[k], face[(k + 1) % n]);
        (a.min(b), a.max(b)) == edge
    })
}

/// The polygon a side's first step crosses: for the Next side the one
/// wound along `seed` from its lower to its higher point (as plain Next
/// crosses), for the Previous side the other. A border edge has only one
/// side to cross.
fn start_face(mesh: &Mesh, faces: &PointFaces, seed: (u32, u32), next: bool) -> Result<usize> {
    let using = faces_on(mesh, faces, seed);
    let along = |f: &usize| {
        let v = &mesh.faces[*f].vertices;
        side_of(v, seed).is_some_and(|k| v[k] == seed.0)
    };
    match using.as_slice() {
        [only] => Ok(*only),
        [_, _] => using
            .iter()
            .copied()
            .find(|f| along(f) == next)
            .ok_or_else(|| "Add Next/Previous Loop needs consistently wound polygons".into()),
        _ => Err(NEEDS_EDGE.into()),
    }
}

/// The side of quad `face` opposite `edge`, stored (lower, higher).
fn opposite_edge(mesh: &Mesh, face: usize, edge: (u32, u32)) -> Result<(u32, u32)> {
    let v = &mesh.faces[face].vertices;
    if v.len() != 4 {
        return Err(NOT_QUAD.into());
    }
    let k = side_of(v, edge).ok_or("Invalid loop incidence")?;
    let (a, b) = (v[(k + 2) % 4], v[(k + 3) % 4]);
    Ok((a.min(b), a.max(b)))
}
