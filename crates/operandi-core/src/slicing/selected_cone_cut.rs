//! Loop Slice with tip triangles or an n-gon cap selected (spec
//! loop-slice-cone-2026-12-22, LSC-23, LSC-27, LSC-28). Slice Selected on
//! or off gives the same cut here (LSC-23), and the unselected polygons
//! beside the cut only take its end points.
//!
//! Other polygon selections (a lone triangle, a cap with triangles, quads)
//! aren't covered by these rules and keep the usual walk.
use super::slice::{Ring, orient_exit, walk_ring};
use crate::{Mesh, Result};
use std::collections::{BTreeMap, BTreeSet};

/// The fewest sides a selected cap has for LSC-28 (measured 7, 8 and 24
/// sides; a lone quad is a plain ring, LSC-18).
const CAP_MIN_SIDES: usize = 5;

/// The cut for these selected polygons, if they are a run of a tip's
/// triangles (LSC-27) or one n-gon (LSC-28).
pub(super) fn selected_cone_ring(
    mesh: &Mesh,
    selected: &[u32],
    ngon: bool,
) -> Result<Option<Ring>> {
    let faces: BTreeSet<usize> = selected
        .iter()
        .map(|&f| f as usize)
        .filter(|&f| f < mesh.faces.len() && !mesh.is_polyline(f))
        .collect();
    match faces.len() {
        0 => Ok(None),
        1 => Ok(faces.first().and_then(|&f| cap_ring(mesh, f, ngon))),
        _ => tip_run_ring(mesh, &faces),
    }
}

/// LSC-28: a lone n-gon is cut from the middle of its first side (its
/// points 0 and 1 in its own order) to the middle of side n / 2 (rounded
/// down). Measured on cone caps, where the usual walk from that side finds
/// no quad; where it does find one (a cylinder's cap) the walk is kept
/// (provisional, LSC-Q4).
fn cap_ring(mesh: &Mesh, face: usize, ngon: bool) -> Option<Ring> {
    let vs = &mesh.faces[face].vertices;
    let n = vs.len();
    if n < CAP_MIN_SIDES || walk_ring(mesh, vs[0], vs[1], None, ngon).is_ok() {
        return None;
    }
    let k = n / 2;
    // The far side runs back toward point 0's side, as across a quad.
    let far = (vs[(k + 1) % n], vs[k]);
    Some(Ring {
        edges: vec![(vs[0], vs[1]), far],
        splits: vec![(face, [0, 1])],
        closed: false,
    })
}

/// A selected triangle at the tip, its two other points in its own order
/// (`from` then `to`, round the rim).
struct TipTriangle {
    face: usize,
    from: u32,
    to: u32,
}

/// LSC-27: two or more neighbouring triangles of one tip (a point with only
/// triangles round it), walked the way their own point order runs round the
/// rim. The cut comes in through the first triangle's back edge to the tip,
/// crosses the shared tip edges and leaves through the last triangle's rim
/// edge. A run round the whole tip is a closed ring round it (LSC-19).
fn tip_run_ring(mesh: &Mesh, faces: &BTreeSet<usize>) -> Result<Option<Ring>> {
    if faces.iter().any(|&f| mesh.faces[f].vertices.len() != 3) {
        return Ok(None);
    }
    let Some(tip) = only_tip(mesh, faces) else {
        return Ok(None);
    };
    let tris: Vec<TipTriangle> = faces
        .iter()
        .filter_map(|&face| {
            let vs = &mesh.faces[face].vertices;
            let i = vs.iter().position(|&v| v == tip)?;
            Some(TipTriangle {
                face,
                from: vs[(i + 1) % 3],
                to: vs[(i + 2) % 3],
            })
        })
        .collect();
    let by_from: BTreeMap<u32, usize> = tris.iter().enumerate().map(|(k, t)| (t.from, k)).collect();
    if by_from.len() != tris.len() {
        return Ok(None);
    }
    let ends: BTreeSet<u32> = tris.iter().map(|t| t.to).collect();
    let Some(first) = tris.iter().position(|t| !ends.contains(&t.from)) else {
        // Every triangle round the tip: a closed ring round it.
        return Ok(Some(super::point_loop::loop_round(mesh, tip)?));
    };
    let mut order = vec![first];
    while let Some(&next) = by_from.get(&tris[order[order.len() - 1]].to) {
        order.push(next);
    }
    if order.len() != tris.len() {
        // Not one run of neighbours (not measured).
        return Ok(None);
    }
    let mut edges = vec![(tip, tris[first].from)];
    let mut splits = Vec::with_capacity(order.len());
    for (k, &t) in order.iter().enumerate() {
        let tri = &tris[t];
        let exit = if k + 1 == order.len() {
            (tri.from, tri.to)
        } else {
            (tip, tri.to)
        };
        let (p, q) = edges[edges.len() - 1];
        let Some(oriented) = orient_exit(&mesh.faces[tri.face].vertices, p, q, exit) else {
            return Ok(None);
        };
        edges.push(oriented);
        splits.push((tri.face, [edges.len() - 2, edges.len() - 1]));
    }
    Ok(Some(Ring {
        edges,
        splits,
        closed: false,
    }))
}

/// The one point all `faces` share that has only triangles round it, if
/// exactly one does.
fn only_tip(mesh: &Mesh, faces: &BTreeSet<usize>) -> Option<u32> {
    let point_faces = mesh.point_faces();
    let mut shared: Option<BTreeSet<u32>> = None;
    for &f in faces {
        let here: BTreeSet<u32> = mesh.faces[f].vertices.iter().copied().collect();
        shared = Some(match shared {
            None => here,
            Some(s) => s.intersection(&here).copied().collect(),
        });
    }
    let tips: Vec<u32> = shared?
        .into_iter()
        .filter(|&v| {
            point_faces.of(v).iter().all(|&f| {
                let f = f as usize;
                mesh.is_polyline(f) || mesh.faces[f].vertices.len() == 3
            })
        })
        .collect();
    match tips.as_slice() {
        [tip] => Some(*tip),
        _ => None,
    }
}
