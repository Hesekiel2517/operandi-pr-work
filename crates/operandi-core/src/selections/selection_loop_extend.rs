//! Add Next Loop / Add Previous Loop (GitHub #886, provisional:
//! SEL-Q-LOOP-02). They keep the selection and add one more parallel loop
//! beside it, growing a band outward: Add Next on the Next side of the
//! first selected loop, Add Previous on the Previous side (Sylvain,
//! 2026-12-08). Each press steps from the first loop through the loops
//! already selected on that side and adds the first one that isn't.
//!
//! Polygons step with Next / Previous Loop's own rule
//! (`selection_neighbour_loop::polygons`), which keeps moving away when
//! repeated. Edges can't: plain Next and Previous both cross the same
//! polygon. Here Add Next crosses the polygon whose winding runs along the
//! first selected edge from its lower to its higher point (the one plain
//! Next crosses) and Add Previous the other one, then keeps crossing
//! quads away from the first loop. Points aren't covered yet.
use crate::selection_neighbour_loop as neighbour;
use crate::topology_cache::PointFaces;
use crate::{Mesh, Mode, Result, Scene, SelectionOperation};
use std::collections::HashSet;

const NEEDS_POLYGON_LOOP: &str =
    "Add Next/Previous Loop needs a polygon loop selected (use Loop first)";
const NEEDS_EDGE: &str = "Add Next/Previous Loop needs an edge loop selected (use Loop first)";
const SIDE_FULL: &str = "Every loop on that side is already selected";
const NOT_QUAD: &str =
    "Add Next/Previous Loop stops at a pole: the polygon beside this loop isn't a quad";

impl Scene {
    /// Add Next Loop (`next`) or Add Previous Loop on the active mesh, in
    /// Polygons or Edges mode. The new loop goes after the selection, in
    /// loop order; a refusal leaves the selection as it was.
    pub(crate) fn add_neighbour_loop(&mut self, next: bool) -> Result<()> {
        match self.selection.mode {
            Mode::Polygon => self.add_polygon_loop(next),
            Mode::Edge => self.add_edge_loop(next),
            _ => Err("Add Next/Previous Loop works on polygon and edge loops".into()),
        }
    }

    fn add_polygon_loop(&mut self, next: bool) -> Result<()> {
        let picked: Vec<u32> = self.selection.faces.to_vec();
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
        let mut current = seed.clone();
        // Each step moves one loop further out; a band can't hold more
        // loops than the mesh has polygons.
        for _ in 0..=mesh.faces.len() {
            let stepped = neighbour::polygons(mesh, &current, next)?;
            let added: Vec<u32> = stepped
                .iter()
                .map(|&f| f as u32)
                .filter(|f| !selected.contains(f))
                .collect();
            if !added.is_empty() {
                let mut faces = picked;
                faces.extend(added);
                self.selection.faces = faces.into();
                return Ok(());
            }
            if same_members(&stepped, &seed) {
                break;
            }
            current = stepped;
        }
        Err(SIDE_FULL.into())
    }

    fn add_edge_loop(&mut self, next: bool) -> Result<()> {
        let picked: Vec<(u32, u32)> = self.selection.edges.to_vec();
        let &seed = picked.first().ok_or(NEEDS_EDGE)?;
        let selected: HashSet<(u32, u32)> = picked.iter().copied().collect();
        let mesh = &self.active().ok_or("Select a visible mesh")?.mesh;
        let faces = mesh.point_faces();
        let mut face = start_face(mesh, &faces, seed, next)?;
        let mut edge = seed;
        // One probe, reused for every loop walked.
        let mut probe = self.clone();
        for _ in 0..=mesh.faces.len() {
            let opposite = opposite_edge(mesh, face, edge)?;
            if opposite == seed {
                break;
            }
            probe.selection.edges = vec![opposite].into();
            let walked: Vec<(u32, u32)> = match probe.selection_operation(SelectionOperation::Loop)
            {
                Ok(()) => probe.selection.edges.to_vec(),
                Err(_) => vec![opposite],
            };
            let added: Vec<(u32, u32)> = walked
                .into_iter()
                .filter(|e| !selected.contains(e))
                .collect();
            if !added.is_empty() {
                let mut edges = picked;
                edges.extend(added);
                self.selection.edges = edges.into();
                return Ok(());
            }
            let Some(beyond) = faces_on(mesh, &faces, opposite)
                .into_iter()
                .find(|&f| f != face)
            else {
                break;
            };
            (edge, face) = (opposite, beyond);
        }
        Err(SIDE_FULL.into())
    }
}

/// Whether `a` and `b` hold the same polygons.
fn same_members(a: &[usize], b: &[usize]) -> bool {
    let a: HashSet<usize> = a.iter().copied().collect();
    a.len() == b.len() && b.iter().all(|f| a.contains(f))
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

/// The polygon the first step crosses: for Add Next the one wound along
/// `seed` from its lower to its higher point (as plain Next crosses), for
/// Add Previous the other. A border edge has only one side to cross.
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
