//! Edge Slice, Multi Slice (#1214): a click far from the last cut point
//! joins them with a straight line, and every edge that line crosses gets a
//! cut point. The line is straight on screen (provisional: behaviour note
//! 1214, open question O1), so the caller passes the projection.
use crate::slice::SlicePoint;
use crate::slice_cut::faces_of_edge;
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};

/// A crossing must lie this far along the line past the previous one
/// (a fraction of the whole line), so a corner hit is not counted twice.
const MIN_STEP: f64 = 1e-9;
/// How far past the line's start the walk looks to tell which polygon the
/// line enters (a fraction of the line).
const ENTRY_PROBE: f64 = 1e-4;

/// The cut points between `from` and `to`: one on each edge the straight
/// line crosses, in order. Empty when the two already share a polygon (the
/// ordinary rule joins them), and an error when the line leaves the mesh
/// before it reaches `to`.
pub fn multi_slice_route(
    mesh: &Mesh,
    project: &dyn Fn(DVec3) -> Option<DVec2>,
    from: &SlicePoint,
    to: &SlicePoint,
) -> Result<Vec<SlicePoint>> {
    // Use the same welded endpoints as the cut so the walk can use every
    // face at a corner, including faces that do not touch the picked edge.
    let from = from.with_end_welded();
    let to = to.with_end_welded();
    let point_faces = mesh.point_faces();
    let faces_of = |p: &SlicePoint| -> Vec<usize> {
        match *p {
            SlicePoint::Edge { a, b, .. } => faces_of_edge(mesh, &point_faces, a, b),
            SlicePoint::Inside { face, .. } => vec![face as usize],
            SlicePoint::Vertex { v } => point_faces
                .of(v)
                .iter()
                .map(|&f| f as usize)
                .filter(|&f| !mesh.is_polyline(f))
                .collect(),
        }
    };
    let local = |p: &SlicePoint| -> Option<DVec3> {
        Some(match *p {
            SlicePoint::Edge { a, b, t } => {
                let (pa, pb) = (
                    *mesh.vertices.get(a as usize)?,
                    *mesh.vertices.get(b as usize)?,
                );
                pa.lerp(pb, t)
            }
            SlicePoint::Inside { at, .. } => at,
            SlicePoint::Vertex { v } => *mesh.vertices.get(v as usize)?,
        })
    };
    let start_faces = faces_of(&from);
    let target_faces = faces_of(&to);
    if start_faces.iter().any(|f| target_faces.contains(f)) {
        return Ok(Vec::new());
    }
    let off_screen = || "A slice point is off the screen".to_string();
    let p = project(local(&from).ok_or("A slice point is no longer in the mesh")?)
        .ok_or_else(off_screen)?;
    let q = project(local(&to).ok_or("A slice point is no longer in the mesh")?)
        .ok_or_else(off_screen)?;
    let line = q - p;
    let screen = |f: usize| -> Option<Vec<DVec2>> {
        mesh.faces[f]
            .vertices
            .iter()
            .map(|&v| project(*mesh.vertices.get(v as usize)?))
            .collect()
    };
    // The polygon the line runs into from `from`.
    let entry_point = p + line * ENTRY_PROBE;
    let mut face = start_faces
        .iter()
        .copied()
        .find(|&f| screen(f).is_some_and(|poly| inside(&poly, entry_point)))
        .ok_or("The line leaves the surface at its start")?;
    let mut entered: Option<(u32, u32)> = None;
    let mut at = MIN_STEP;
    let mut route = Vec::new();
    for _ in 0..=mesh.faces.len() {
        let poly = screen(face).ok_or_else(off_screen)?;
        let vs = &mesh.faces[face].vertices;
        let n = vs.len();
        // The nearest crossing ahead through an edge other than the one
        // the line came in by.
        let mut best: Option<(f64, usize, f64)> = None;
        for i in 0..n {
            let (u, v) = (vs[i], vs[(i + 1) % n]);
            if entered.is_some_and(|e| e == edge_key(u, v)) {
                continue;
            }
            let Some((s, t)) = cross(p, line, poly[i], poly[(i + 1) % n]) else {
                continue;
            };
            if s > at && best.is_none_or(|b| s < b.0) {
                best = Some((s, i, t));
            }
        }
        let (s, i, t) = best.ok_or("The line leaves the surface before it reaches the click")?;
        let (u, v) = (vs[i], vs[(i + 1) % n]);
        route.push(SlicePoint::Edge { a: u, b: v, t });
        let next = faces_of_edge(mesh, &point_faces, u, v)
            .into_iter()
            .find(|&f| f != face)
            .ok_or("The line leaves the surface before it reaches the click")?;
        if target_faces.contains(&next) {
            return Ok(route);
        }
        face = next;
        entered = Some(edge_key(u, v));
        at = s + MIN_STEP;
    }
    Err("The line does not reach the click".into())
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// Where the line `p + s * d` crosses the segment `a`-`b`: `s` along the
/// line and `t` along the segment (0..1).
fn cross(p: DVec2, d: DVec2, a: DVec2, b: DVec2) -> Option<(f64, f64)> {
    let e = b - a;
    let denom = d.perp_dot(e);
    if denom.abs() < 1e-12 {
        return None;
    }
    let w = a - p;
    let s = w.perp_dot(e) / denom;
    let t = w.perp_dot(d) / denom;
    ((0. ..=1.).contains(&t) && s <= 1. + 1e-9).then_some((s, t))
}

fn inside(poly: &[DVec2], p: DVec2) -> bool {
    let mut hit = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            hit = !hit;
        }
    }
    hit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Face;

    /// A grid of `n` by `n` unit quads in the XY plane, seen from above.
    fn grid(n: u32) -> Mesh {
        let mut m = Mesh::default();
        for y in 0..=n {
            for x in 0..=n {
                m.vertices.push(DVec3::new(f64::from(x), f64::from(y), 0.));
            }
        }
        let at = |x: u32, y: u32| y * (n + 1) + x;
        for y in 0..n {
            for x in 0..n {
                m.faces.push(Face {
                    vertices: vec![at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)],
                    uv: None,
                    material: "M".into(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
            }
        }
        m
    }

    fn top(p: DVec3) -> Option<DVec2> {
        Some(DVec2::new(p.x, p.y))
    }

    /// Bottom edge of column `x` and top edge of column `x`, mid-point.
    fn bottom_edge(x: u32) -> SlicePoint {
        SlicePoint::Edge {
            a: x,
            b: x + 1,
            t: 0.5,
        }
    }

    #[test]
    fn a_far_click_gets_a_cut_point_on_every_crossed_edge() {
        let m = grid(6);
        let from = bottom_edge(0);
        // The top edge of row 5, column 4 (vertices 5*7+4 .. +5, then 6 rows up).
        let to = SlicePoint::Edge {
            a: 6 * 7 + 4,
            b: 6 * 7 + 5,
            t: 0.5,
        };
        let route = multi_slice_route(&m, &top, &from, &to).unwrap();
        assert!(route.len() >= 5, "{route:?}");
        // Every consecutive pair shares a polygon, as the cut needs.
        let pf = m.point_faces();
        let faces = |p: &SlicePoint| match *p {
            SlicePoint::Edge { a, b, .. } => faces_of_edge(&m, &pf, a, b),
            _ => Vec::new(),
        };
        let mut all = vec![from];
        all.extend(route);
        all.push(to);
        for w in all.windows(2) {
            let (a, b) = (faces(&w[0]), faces(&w[1]));
            assert!(a.iter().any(|f| b.contains(f)), "{w:?}");
        }
    }

    #[test]
    fn points_on_one_polygon_need_no_route() {
        let m = grid(3);
        let from = bottom_edge(0);
        let to = SlicePoint::Edge { a: 4, b: 5, t: 0.5 };
        assert!(multi_slice_route(&m, &top, &from, &to).unwrap().is_empty());
    }

    #[test]
    fn a_line_off_the_surface_is_an_error() {
        let m = grid(2);
        let from = bottom_edge(0);
        // Hidden: nothing projects.
        assert!(multi_slice_route(&m, &|_| None, &from, &SlicePoint::Vertex { v: 8 }).is_err());
    }
}
