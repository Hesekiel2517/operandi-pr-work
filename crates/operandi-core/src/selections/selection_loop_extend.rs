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
use super::element_state::Protection;
use crate::selection::LoopIncidence;
use crate::selection_neighbour_loop as neighbour;
use crate::topology_cache::PointFaces;
use crate::{Mesh, Mode, Result, Scene, Selection};
use std::collections::HashSet;
use std::hash::Hash;

const NEEDS_POLYGON_LOOP: &str =
    "Add Next/Previous Loop needs a polygon loop selected (use Loop first)";
const NEEDS_EDGE: &str = "Add Next/Previous Loop needs an edge loop selected (use Loop first)";
const SIDE_FULL: &str = "Every loop on that side is already selected";
const NOT_QUAD: &str =
    "Add Next/Previous Loop stops at a pole: the polygon beside this loop isn't a quad";

type Edge = (u32, u32);

/// One side of the band, stepping out from the first loop.
struct Side<T> {
    first: Vec<T>,
    outer: Vec<T>,
    wrapped: bool,
    beyond: Result<Vec<T>>,
}

impl Scene {
    /// Extend or unstack the band on the active mesh. Errors leave the
    /// selection intact.
    pub(crate) fn add_neighbour_loop(&mut self, next: bool) -> Result<()> {
        let mesh = &self.active().ok_or("Select a visible mesh")?.mesh;
        let mut result = self.selection.clone();
        match self.selection.mode {
            Mode::Polygon => {
                let picked = self.selection.faces.to_vec();
                result.faces = polygon_band(mesh, picked, next)?.into();
            }
            Mode::Edge => {
                let picked = self.selection.edges.to_vec();
                result.edges = edge_band(mesh, picked, next)?.into();
            }
            _ => return Err("Add Next/Previous Loop works on polygon and edge loops".into()),
        }
        self.check_loop_band_protection(&result)?;
        self.selection = result;
        Ok(())
    }

    /// The normal protection filter would leave a partial loop that the
    /// next press could neither extend nor unstack. Refuse the whole step.
    pub(super) fn check_loop_band_protection(&self, result: &Selection) -> Result<()> {
        let item = self.active().ok_or("Select a visible mesh")?;
        let Some(protection) = Protection::of(&item.mesh, &item.elements) else {
            return Ok(());
        };
        let blocked = match result.mode {
            Mode::Polygon => added_is_blocked(&self.selection.faces, &result.faces, |face| {
                protection.face_blocked(face)
            }),
            Mode::Edge => added_is_blocked(&self.selection.edges, &result.edges, |(a, b)| {
                protection.edge_blocked(a, b)
            }),
            _ => false,
        };
        if blocked {
            return Err("Add Next/Previous Loop reached locked or hidden geometry".into());
        }
        Ok(())
    }
}

fn added_is_blocked<T: Copy + Eq + Hash>(
    before: &[T],
    after: &[T],
    blocked: impl Fn(T) -> bool,
) -> bool {
    let before: HashSet<_> = before.iter().copied().collect();
    after
        .iter()
        .copied()
        .any(|entry| !before.contains(&entry) && blocked(entry))
}

fn polygon_band(mesh: &Mesh, picked: Vec<u32>, next: bool) -> Result<Vec<u32>> {
    let [first, rest @ ..] = picked.as_slice() else {
        return Err(NEEDS_POLYGON_LOOP.into());
    };
    let edges = mesh.edges();
    let incidence = LoopIncidence::new(mesh, &edges);
    let first = *first as usize;
    let adjacent: HashSet<usize> = incidence.faces[first]
        .iter()
        .filter_map(|&edge| incidence.across(edge, first))
        .collect();
    let second = rest
        .iter()
        .map(|&f| f as usize)
        .find(|f| adjacent.contains(f))
        .ok_or(NEEDS_POLYGON_LOOP)?;
    // Use the same direction seed as plain Next / Previous: the earliest
    // picked neighbour of the first polygon.
    let on_loop: HashSet<usize> =
        crate::selection_polygon_loop::polygon_loops(&incidence, &[first, second])?
            .into_iter()
            .collect();
    let seed: Vec<_> = picked
        .iter()
        .copied()
        .filter(|&f| on_loop.contains(&(f as usize)))
        .collect();
    let selected = picked.iter().copied().collect();
    let [this, other] = [next, !next].map(|side| {
        walk_side(&seed, &selected, |current| {
            let ordered: Vec<_> = current.iter().map(|&f| f as usize).collect();
            Ok(neighbour::outward_polygons(mesh, &ordered, side)?
                .into_iter()
                .map(|f| f as u32)
                .collect())
        })
    });
    step_band(picked, this, other)
}

fn edge_band(mesh: &Mesh, picked: Vec<Edge>, next: bool) -> Result<Vec<Edge>> {
    let &anchor = picked.first().ok_or(NEEDS_EDGE)?;
    let faces = mesh.point_faces();
    let starts = start_faces(mesh, &faces, anchor)?;
    let edges = mesh.edges();
    let incidence = LoopIncidence::new(mesh, &edges);
    let walk = |edge: Edge| -> Result<Vec<Edge>> {
        let index = edges.binary_search(&edge).map_err(|_| NEEDS_EDGE)?;
        let loop_edges = incidence
            .walk_edge(&edges, index)
            .ok_or("Add Next/Previous Loop reached an ambiguous edge loop")?;
        Ok(loop_edges.into_iter().map(|i| edges[i]).collect())
    };
    let seed = walk(anchor)?;
    let selected = picked.iter().copied().collect();
    let [this, other] = [next, !next].map(|side| {
        let mut face = starts[usize::from(!side)];
        let mut edge = anchor;
        walk_side(&seed, &selected, |_| {
            let from = face.ok_or(SIDE_FULL)?;
            let opposite = opposite_edge(mesh, from, edge)?;
            face = match faces_on(mesh, &faces, opposite).as_slice() {
                [_] => None,
                [a, b] => Some(if *a == from { *b } else { *a }),
                _ => return Err("Add Next/Previous Loop reached a non-manifold edge".into()),
            };
            edge = opposite;
            walk(opposite)
        })
    });
    step_band(picked, this, other)
}

fn walk_side<T: Copy + Eq + Hash>(
    seed: &[T],
    selected: &HashSet<T>,
    mut step: impl FnMut(&[T]) -> Result<Vec<T>>,
) -> Side<T> {
    let origin: HashSet<T> = seed.iter().copied().collect();
    let mut passed = origin.clone();
    let mut side = Side {
        first: Vec::new(),
        outer: Vec::new(),
        wrapped: false,
        beyond: Err(SIDE_FULL.into()),
    };
    loop {
        let current = if side.outer.is_empty() {
            seed
        } else {
            &side.outer
        };
        let walked = match step(current) {
            Ok(walked) => walked,
            Err(e) => {
                side.beyond = Err(e);
                break;
            }
        };
        if walked.iter().any(|entry| passed.contains(entry)) {
            side.wrapped =
                walked.len() == origin.len() && walked.iter().all(|entry| origin.contains(entry));
            break;
        }
        if walked.iter().any(|entry| !selected.contains(entry)) {
            side.beyond = Ok(walked
                .into_iter()
                .filter(|entry| !selected.contains(entry))
                .collect());
            break;
        }
        if side.first.is_empty() {
            side.first.clone_from(&walked);
        }
        passed.extend(walked.iter().copied());
        side.outer = walked;
    }
    side
}

fn step_band<T: Copy + Eq + Hash>(
    mut picked: Vec<T>,
    this: Side<T>,
    other: Side<T>,
) -> Result<Vec<T>> {
    // A fully selected closed band reads as a stack in both directions.
    // Its first added loop is earlier in pick order than the outermost.
    if this.wrapped && other.wrapped && !this.first.is_empty() && !other.first.is_empty() {
        let first: HashSet<_> = this.first.iter().collect();
        let opposite: HashSet<_> = other.first.iter().collect();
        if picked
            .iter()
            .find(|entry| first.contains(entry) || opposite.contains(entry))
            .is_some_and(|entry| first.contains(entry))
        {
            return Err(SIDE_FULL.into());
        }
    }
    if !other.outer.is_empty() {
        let outer: HashSet<T> = other.outer.into_iter().collect();
        picked.retain(|entry| !outer.contains(entry));
    } else {
        picked.extend(this.beyond?);
    }
    Ok(picked)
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

/// The polygons on the Next and Previous sides of the anchor edge.
fn start_faces(mesh: &Mesh, faces: &PointFaces, seed: Edge) -> Result<[Option<usize>; 2]> {
    let mut starts = [None; 2];
    for face in faces_on(mesh, faces, seed) {
        let vertices = &mesh.faces[face].vertices;
        let side = side_of(vertices, seed).ok_or("Invalid loop incidence")?;
        let direction = usize::from(vertices[side] != seed.0);
        if starts[direction].replace(face).is_some() {
            return Err("Add Next/Previous Loop needs consistently wound manifold polygons".into());
        }
    }
    if starts == [None; 2] {
        return Err(NEEDS_EDGE.into());
    }
    Ok(starts)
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
