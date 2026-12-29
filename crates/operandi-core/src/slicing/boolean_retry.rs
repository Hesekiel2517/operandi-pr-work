//! What the Boolean does where points and sides nearly fall together, so a
//! good cut isn't refused over a leftover thinner than anyone can see.
use crate::boolean::Tri;
use glam::{DVec2, DVec3};
use std::collections::HashMap;

/// A shell thinner than this share of the inputs' size has nothing inside.
const FLAT_SHARE: f64 = 1e-9;
/// The engine triangulator's slack, as a share of the polygon's size.
const TRIANGLE_SHARE: f64 = 1e-9;

/// `points` (one polygon) triangulated by the engine's own routine, which
/// copes with corners that nearly touch. `None` unless the triangles use
/// each side once and pair up everywhere else.
pub(crate) fn engine_triangles(points: &[DVec3]) -> Option<Vec<[usize; 3]>> {
    let n = points.len();
    let chart = crate::polygon_triple::chart_projected(points, false).ok()?;
    let ring: Vec<[f64; 2]> = chart.points.iter().map(DVec2::to_array).collect();
    let slack = chart.extent * TRIANGLE_SHARE;
    let run = std::panic::AssertUnwindSafe(|| manifold3d::triangulate_polygons(&[ring], slack));
    let triangles = std::panic::catch_unwind(run).ok()??;
    let triangles: Vec<[usize; 3]> = (triangles.iter()).map(|t| t.map(|i| i as usize)).collect();
    let mut uses: HashMap<(usize, usize), i32> = HashMap::new();
    for t in &triangles {
        for k in 0..3 {
            *uses.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    for i in 0..n {
        *uses.entry(((i + 1) % n, i)).or_default() += 1;
    }
    let whole = triangles.len() == n - 2
        && (uses.iter()).all(|(&(a, b), &count)| count == 1 && uses.contains_key(&(b, a)));
    whole.then_some(triangles)
}

/// Two triangles for a four-sided polygon whose sides cross as seen from
/// its front, split so that they face the same way as nearly as can be.
/// `None` if either would be flat.
pub(crate) fn twisted_quad(points: &[DVec3]) -> Option<Vec<[usize; 3]>> {
    if points.len() != 4 {
        return None;
    }
    let normal = |t: [usize; 3]| {
        let [a, b, c] = t.map(|i| points[i]);
        (b - a).cross(c - a).try_normalize()
    };
    let bend = |[s, t]: [[usize; 3]; 2]| Some((normal(s)?.dot(normal(t)?), vec![s, t]));
    let ways = [[[0, 1, 2], [0, 2, 3]], [[1, 2, 3], [1, 3, 0]]];
    let best = (ways.into_iter().filter_map(bend)).max_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(best.1)
}

/// Takes out the closed shells with nothing inside them, which an engine
/// leaves where two sides lie on each other.
pub(crate) fn drop_flat_shells(m: &mut Tri, size: f64) {
    let shell = shells(m);
    let count = shell.iter().max().map_or(0, |&s| s + 1);
    let mut volume = vec![0.; count];
    let mut area = vec![0.; count];
    let mut from = vec![None; count];
    for (t, &s) in m.tris.iter().zip(&shell) {
        let from = *from[s].get_or_insert(m.pos[t[0] as usize]);
        let [a, b, c] = t.map(|i| m.pos[i as usize] - from);
        volume[s] += a.dot(b.cross(c)) / 6.;
        area[s] += (b - a).cross(c - a).length() / 2.;
    }
    let flat: Vec<bool> = (volume.iter().zip(&area))
        .map(|(v, a)| v.abs() <= a * size * FLAT_SHARE)
        .collect();
    if !flat.contains(&true) {
        return;
    }
    let mut keep = shell.iter().map(|&s| !flat[s]);
    m.tris.retain(|_| keep.next().unwrap_or(true));
    let mut keep = shell.iter().map(|&s| !flat[s]);
    m.owner.retain(|_| keep.next().unwrap_or(true));
}

/// Each triangle's connected shell, numbered from 0.
fn shells(m: &Tri) -> Vec<usize> {
    let mut parent: Vec<u32> = (0..m.pos.len() as u32).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    for &[a, b, c] in &m.tris {
        let a = root(&mut parent, a);
        for other in [b, c] {
            let other = root(&mut parent, other);
            parent[other as usize] = a;
        }
    }
    let mut number: HashMap<u32, usize> = HashMap::new();
    (m.tris.iter())
        .map(|t| {
            let next = number.len();
            *number.entry(root(&mut parent, t[0])).or_insert(next)
        })
        .collect()
}

/// Whether two solids of the same volume have it in the same place: the
/// same first and second moments. Flaps with nothing inside don't count.
pub(crate) fn same_volume_in_place(a: &Tri, b: &Tri, tol: f64, size: f64) -> bool {
    let ((a1, a2), (b1, b2)) = (moments(a), moments(b));
    (a1 - b1).abs().max_element() <= tol * size
        && (a2 - b2).abs().max_element() <= tol * size * size
}

/// The integrals of x and of x squared over the solid, along each axis.
fn moments(m: &Tri) -> (DVec3, DVec3) {
    let mut out = (DVec3::ZERO, DVec3::ZERO);
    for t in &m.tris {
        let [a, b, c] = t.map(|i| m.pos[i as usize]);
        let volume = a.dot(b.cross(c)) / 6.;
        out.0 += volume * (a + b + c) / 4.;
        out.1 += volume * (a * a + b * b + c * c + a * b + b * c + c * a) / 10.;
    }
    out
}

/// A polygon's corners after nearby points were joined. Where it now comes
/// back to a point it is pinched into separate loops; what is left of a
/// strip whose two sides fell together has no loop and is gone.
pub(crate) fn simple_loops(corners: Vec<u32>) -> Vec<Vec<u32>> {
    let mut loops = Vec::new();
    let mut open: Vec<u32> = Vec::with_capacity(corners.len());
    for v in corners {
        if let Some(at) = open.iter().position(|&o| o == v) {
            let pinched = open.split_off(at);
            if pinched.len() > 2 {
                loops.push(pinched);
            }
        }
        open.push(v);
    }
    if open.len() > 2 {
        loops.push(open);
    }
    loops
}
