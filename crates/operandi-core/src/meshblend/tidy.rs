//! Tidy the faces a strip cuts (MeshBlend B2/B4 "good and never broken").
//!
//! The cut leaves each touched source polygon as a few pieces whose edges
//! run from the strip's edge to the polygon's old corners. On a big flat
//! polygon (a one-segment cube's side, a cylinder's cap) no split into
//! triangles of only those points avoids long slivers. So each cut polygon
//! that is flat is re-meshed: its outline (every edge it shares with a
//! neighbour, kept exactly so the weld holds) becomes a constrained
//! Delaunay triangulation, refined with new points inside until no corner
//! is sharper than about 25° (spade, MIT OR Apache-2.0). Gently curved
//! polygons (a smooth source's surface, #290) are re-meshed the same way
//! in their average plane, and each new point is lifted back onto the
//! polygon's old surface, so the shape doesn't change. Polygons bent more
//! than that are left as they are.
use super::evaluate::Origin;
use crate::Mesh;
use glam::{DVec2, DVec3};
use spade::{
    AngleLimit, ConstrainedDelaunayTriangulation, Point2, RefinementParameters, Triangulation,
};
use std::collections::{BTreeMap, HashMap};

/// A re-meshed region: the polygons it replaces, and its new triangles,
/// each with the polygon (of those) it lies on.
type Remeshed = (Vec<usize>, Vec<(usize, Vec<u32>)>);

/// The most source polygons re-meshed together as one patch (#290). Big
/// enough to take in the cut polygons around one sliver, small enough to
/// keep each re-mesh quick and the patch nearly flat.
const MAX_PATCH: usize = 8;

/// Re-mesh the cut flat or gently curved polygons of `mesh` in place.
/// `origin` says which source polygon each polygon came from and whether
/// it may be re-meshed (surface pieces only); it is updated to match.
/// `width` sets the smallest new triangle (no smaller than a quarter of
/// the strip width).
pub(crate) fn tidy(mesh: &mut Mesh, origin: &mut Vec<(Origin, bool)>, width: f64) {
    let mut groups: BTreeMap<(u64, u32), Vec<usize>> = BTreeMap::new();
    for (f, (o, surface)) in origin.iter().enumerate() {
        if *surface && o.polygon != u32::MAX {
            groups.entry((o.item, o.polygon)).or_default().push(f);
        }
    }
    // Only polygons the cut split into pieces.
    let (items, cut): (Vec<u64>, Vec<Vec<usize>>) = groups
        .into_iter()
        .filter(|(_, g)| g.len() >= 2)
        .map(|((item, _), g)| (item, g))
        .unzip();
    let mut replace: Vec<Remeshed> = Vec::new();
    for patch in patches(mesh, &cut, &items) {
        let faces: Vec<usize> = patch.iter().flat_map(|&g| cut[g].iter().copied()).collect();
        if let Some(tris) = remesh(mesh, &faces, width) {
            replace.push((faces, tris));
            continue;
        }
        // The patch as a whole bends too much: its first half (the seed
        // and its nearest neighbours), then smaller, then each polygon
        // with a thin triangle alone.
        let mut done = 0;
        let mut take = patch.len() / 2;
        while take >= 1 && done == 0 {
            let faces: Vec<usize> = patch[..take]
                .iter()
                .flat_map(|&g| cut[g].iter().copied())
                .collect();
            if let Some(tris) = remesh(mesh, &faces, width) {
                replace.push((faces, tris));
                done = take;
            }
            take /= 2;
        }
        for &g in &patch[done.max(1)..] {
            if cut[g].iter().any(|&f| thin(mesh, f))
                && let Some(tris) = remesh(mesh, &cut[g], width)
            {
                replace.push((cut[g].clone(), tris));
            }
        }
    }
    apply(mesh, origin, replace);
}

/// Patches of cut polygons (indices into `cut`) to re-mesh together: each
/// starts at a polygon with a thin triangle and takes in the cut polygons
/// next to it (same source item, sharing an edge) that face within
/// [`MAX_TILT_DEG`] of it, up to [`MAX_PATCH`]. The edges between them are
/// then free to move, so a sliver squeezed against a polygon edge (the
/// strip's edge running close beside it) can be fixed. Greedy in polygon
/// order, so the result repeats (ST-09).
fn patches(mesh: &Mesh, cut: &[Vec<usize>], items: &[u64]) -> Vec<Vec<usize>> {
    let mut by_edge: HashMap<(u32, u32), usize> = HashMap::new();
    for (g, faces) in cut.iter().enumerate() {
        for &f in faces {
            let v = &mesh.faces[f].vertices;
            for k in 0..v.len() {
                by_edge.insert((v[k], v[(k + 1) % v.len()]), g);
            }
        }
    }
    let normal = |g: usize| {
        let tris = region_triangles(mesh, &cut[g]);
        tris.iter()
            .map(|&(t, _)| tri_normal(mesh, t))
            .sum::<DVec3>()
            .normalize_or_zero()
    };
    let min_cos = MAX_TILT_DEG.to_radians().cos();
    let mut taken = vec![false; cut.len()];
    let mut out = Vec::new();
    for seed in 0..cut.len() {
        if taken[seed] || !cut[seed].iter().any(|&f| thin(mesh, f)) {
            continue;
        }
        taken[seed] = true;
        let facing = normal(seed);
        let mut patch = vec![seed];
        let mut k = 0;
        while k < patch.len() && patch.len() < MAX_PATCH {
            let mut next: Vec<usize> = Vec::new();
            for &f in &cut[patch[k]] {
                let v = &mesh.faces[f].vertices;
                for j in 0..v.len() {
                    if let Some(&h) = by_edge.get(&(v[(j + 1) % v.len()], v[j])) {
                        next.push(h);
                    }
                }
            }
            next.sort_unstable();
            next.dedup();
            for h in next {
                if patch.len() < MAX_PATCH
                    && !taken[h]
                    && items[h] == items[seed]
                    && normal(h).dot(facing) >= min_cos
                {
                    taken[h] = true;
                    patch.push(h);
                }
            }
            k += 1;
        }
        out.push(patch);
    }
    out
}

/// Swap each re-meshed region's polygons for its new triangles; each new
/// triangle keeps the polygon (material, part, origin) it lies on.
fn apply(mesh: &mut Mesh, origin: &mut Vec<(Origin, bool)>, replace: Vec<Remeshed>) {
    if replace.is_empty() {
        return;
    }
    let mut gone = vec![false; mesh.faces.len()];
    let mut added: Vec<(usize, Vec<u32>)> = Vec::new();
    for (faces, tris) in replace {
        for &f in &faces {
            gone[f] = true;
        }
        added.extend(tris);
    }
    let mut new_faces = Vec::with_capacity(mesh.faces.len());
    let mut new_origin = Vec::with_capacity(origin.len());
    for (f, face) in mesh.faces.iter().enumerate() {
        if !gone[f] {
            new_faces.push(face.clone());
            new_origin.push(origin[f]);
        }
    }
    for (template, vertices) in added {
        let mut face = mesh.faces[template].clone();
        face.vertices = vertices;
        new_faces.push(face);
        new_origin.push(origin[template]);
    }
    mesh.faces = new_faces.into();
    *origin = new_origin;
}

/// A triangle's normal (not normalised: its length is twice its area).
fn tri_normal(mesh: &Mesh, t: [u32; 3]) -> DVec3 {
    let p = |i: u32| mesh.vertices[i as usize];
    (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]))
}

/// A triangle with a corner under 12°.
fn thin(mesh: &Mesh, f: usize) -> bool {
    let v = &mesh.faces[f].vertices;
    if v.len() != 3 {
        return false;
    }
    let p = v
        .iter()
        .map(|&i| mesh.vertices[i as usize])
        .collect::<Vec<_>>();
    let ang = |a: DVec3, b: DVec3, c: DVec3| (b - a).angle_between(c - a);
    ang(p[0], p[1], p[2])
        .min(ang(p[1], p[2], p[0]))
        .min(ang(p[2], p[0], p[1]))
        < 12f64.to_radians()
}

/// How far a region may bend and still be re-meshed (#290): its points
/// stay within this fraction of its size of one plane. A cheap first
/// check; [`MAX_DEVIATION`] is the one that keeps the shape.
const MAX_BEND: f64 = 0.05;
/// How far a re-meshed triangle's middle may sit off the old surface, as a
/// fraction of the region's typical outline edge: far below what shading
/// shows.
const MAX_DEVIATION: f64 = 0.05;
/// How far apart two cut polygons may face, in degrees, to be re-meshed
/// as one patch. Neighbouring polygons on a two-segment Catmull-Clark
/// box's side differ by about 9°; a 24-sided cylinder's sides by 15°,
/// which stay apart.
const MAX_TILT_DEG: f64 = 12.;
/// A region within this fraction of its size of one plane is flat: new
/// points need no lifting.
const FLAT: f64 = 1e-6;

/// The plane a region is re-meshed in: `origin` and the in-plane axes.
struct Frame {
    origin: DVec3,
    normal: DVec3,
    u: DVec3,
    v: DVec3,
    size: f64,
    /// Not flat to within [`FLAT`]: new points are lifted onto the surface.
    bent: bool,
}

impl Frame {
    fn flat(&self, p: DVec3) -> DVec2 {
        DVec2::new((p - self.origin).dot(self.u), (p - self.origin).dot(self.v))
    }
}

/// The region's triangles, each with the polygon it came from (polygons
/// split from their first corner; the strip builder's pieces are convex).
fn region_triangles(mesh: &Mesh, faces: &[usize]) -> Vec<([u32; 3], usize)> {
    let mut tris = Vec::new();
    for &f in faces {
        let v = &mesh.faces[f].vertices;
        for k in 1..v.len().saturating_sub(1) {
            tris.push(([v[0], v[k], v[k + 1]], f));
        }
    }
    tris
}

/// The region's outline: directed edges with no partner inside it, sorted
/// so the result repeats (ST-09).
fn outline_of(mesh: &Mesh, faces: &[usize]) -> Vec<(u32, u32)> {
    let mut inside: HashMap<(u32, u32), ()> = HashMap::new();
    for &f in faces {
        let v = &mesh.faces[f].vertices;
        for k in 0..v.len() {
            inside.insert((v[k], v[(k + 1) % v.len()]), ());
        }
    }
    let mut outline: Vec<(u32, u32)> = inside
        .keys()
        .copied()
        .filter(|&(a, b)| !inside.contains_key(&(b, a)))
        .collect();
    outline.sort_unstable();
    outline
}

/// The plane to re-mesh `tris` in, or `None` when the region bends more
/// than [`MAX_BEND`] or a piece folds over in that plane (the region has
/// to be a height field over it, so every new point has one place on it).
fn frame(mesh: &Mesh, tris: &[([u32; 3], usize)], points: &[u32]) -> Option<Frame> {
    let p = |i: u32| mesh.vertices[i as usize];
    let normal = tris
        .iter()
        .map(|&(t, _)| tri_normal(mesh, t))
        .sum::<DVec3>()
        .try_normalize()?;
    // A piece whose normal turns away from the plane's folds over in it.
    // Slivers' own normals wander (their corners are nearly in a line), so
    // only the side they face is checked, not how far they tilt.
    if tris
        .iter()
        .any(|&(t, _)| tri_normal(mesh, t).dot(normal) <= 0.)
    {
        return None;
    }
    let at: Vec<DVec3> = points.iter().map(|&i| p(i)).collect();
    let (lo, hi) = crate::boolean::bbox(&at);
    let size = (hi - lo).length();
    let origin = at[0];
    let bend = at
        .iter()
        .map(|&q| (q - origin).dot(normal).abs())
        .fold(0., f64::max);
    if bend > MAX_BEND * size {
        return None;
    }
    let u = normal.any_orthonormal_vector();
    Some(Frame {
        origin,
        normal,
        u,
        v: normal.cross(u),
        size,
        bent: bend > FLAT * size,
    })
}

/// Where a point at `q` (in the frame's plane) sits on the region's own
/// surface, and the polygon there: on the old triangle under it, so a
/// re-meshed curved polygon keeps its shape (#290) and each new triangle
/// keeps its polygon. A flat region's points stay on the plane.
fn locate(mesh: &Mesh, frame: &Frame, tris: &[([u32; 3], usize)], q: DVec2) -> (DVec3, usize) {
    let on_plane = frame.origin + frame.u * q.x + frame.v * q.y;
    // The triangle whose smallest barycentric weight at q is largest: the
    // one containing q, or the nearest one when q sits on a shared edge.
    let mut best = (f64::NEG_INFINITY, on_plane, tris[0].1);
    for &(t, f) in tris {
        let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
        let (fa, fb, fc) = (frame.flat(a), frame.flat(b), frame.flat(c));
        let area = (fb - fa).perp_dot(fc - fa);
        if area.abs() < 1e-300 {
            continue;
        }
        let wa = (fb - q).perp_dot(fc - q) / area;
        let wb = (fc - q).perp_dot(fa - q) / area;
        let wc = 1. - wa - wb;
        let worst = wa.min(wb).min(wc);
        if worst > best.0 {
            best = (worst, a * wa + b * wb + c * wc, f);
        }
    }
    let at = if frame.bent { best.1 } else { on_plane };
    (at, best.2)
}

/// How far from each other, and from the outline, seed points keep, as a
/// fraction of the outline edge they were made for.
const LAYER_GAP: f64 = 0.55;

/// Is `q` inside the outline `segs` (crossing count)?
fn inside(segs: &[(DVec2, DVec2)], q: DVec2) -> bool {
    let mut odd = false;
    for &(a, b) in segs {
        if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            odd = !odd;
        }
    }
    odd
}

/// Distance from `q` to the segment `a`-`b`.
fn to_segment(q: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let t = ((q - a).dot(ab) / ab.length_squared().max(1e-300)).clamp(0., 1.);
    (a + ab * t).distance(q)
}

/// A first row of points just inside the outline (#290): one per outline
/// edge, where the tip of an equilateral triangle on that edge would be.
/// Short edges (the strip's edge, many points close together) then get
/// fat triangles of their own instead of a fan to a far corner, which
/// refinement can't fix because it may not split the outline. A point is
/// dropped when it lands outside, too close to the outline, or too close
/// to one already kept.
fn edge_layer(segs: &[(DVec2, DVec2)]) -> Vec<DVec2> {
    let mut out: Vec<(DVec2, f64)> = Vec::new();
    for &(a, b) in segs {
        let len = a.distance(b);
        let along = (b - a) / len.max(1e-300);
        // The region lies left of its outline edges (counterclockwise).
        let q = (a + b) * 0.5 + along.perp() * (len * 3f64.sqrt() * 0.5);
        let gap = LAYER_GAP * len;
        if inside(segs, q)
            && segs.iter().all(|&(c, d)| to_segment(q, c, d) >= gap)
            && out
                .iter()
                .all(|&(p, l)| p.distance(q) >= LAYER_GAP * l.min(len))
        {
            out.push((q, len));
        }
    }
    out.into_iter().map(|(q, _)| q).collect()
}

/// Seed points inside: a grid at 2.5 × the outline's typical edge length,
/// kept away from the outline. Refinement alone can't fix the slivers
/// along the outline (it may not split those edges), but with points to
/// connect to, the triangulation is even.
fn seed_grid(segs: &[(DVec2, DVec2)], lengths: &[f64]) -> Vec<DVec2> {
    let (lo2, hi2) = segs.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), (a, b)| (lo.min(a.min(*b)), hi.max(a.max(*b))),
    );
    let mut step = 2.5 * lengths[lengths.len() / 2].max(1e-9);
    while ((hi2 - lo2) / step).element_product() > 4000. {
        step *= 1.5;
    }
    let mut out = Vec::new();
    let mut y = lo2.y + step * 0.5;
    while y < hi2.y {
        let mut x = lo2.x + step * 0.5;
        while x < hi2.x {
            let q = DVec2::new(x, y);
            let near = segs.iter().any(|&(a, b)| {
                let ab = b - a;
                let t = ((q - a).dot(ab) / ab.length_squared().max(1e-300)).clamp(0., 1.);
                // A long outline edge can't be split, so points keep far
                // enough off it for the triangles on it to stay fat.
                (a + ab * t).distance(q) < (0.6 * step).max(0.15 * ab.length())
            });
            if !near {
                out.push(q);
            }
            x += step;
        }
        y += step;
    }
    out
}

/// New triangles for the region made of `faces`, or `None` when it bends
/// too much (see [`frame`]) or the mesher can't do it cleanly. New points
/// are lifted onto the region's old surface ([`locate`]). Each triangle
/// comes with the polygon of `faces` it lies on.
fn remesh(mesh: &mut Mesh, faces: &[usize], width: f64) -> Option<Vec<(usize, Vec<u32>)>> {
    let outline = outline_of(mesh, faces);
    let tris = region_triangles(mesh, faces);
    let mut points: Vec<u32> = outline.iter().flat_map(|&(a, b)| [a, b]).collect();
    points.sort_unstable();
    points.dedup();
    let frame = frame(mesh, &tris, &points)?;
    let mut cdt = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    let mut handle_of: HashMap<u32, spade::handles::FixedVertexHandle> = HashMap::new();
    let mut mesh_of: HashMap<usize, u32> = HashMap::new();
    for &i in &points {
        let q = frame.flat(mesh.vertices[i as usize]);
        let h = cdt.insert(Point2::new(q.x, q.y)).ok()?;
        if mesh_of.insert(h.index(), i).is_some() {
            // Two outline points at one place: leave this region alone.
            return None;
        }
        handle_of.insert(i, h);
    }
    for &(a, b) in &outline {
        if !cdt.can_add_constraint(handle_of[&a], handle_of[&b]) {
            return None;
        }
        cdt.add_constraint(handle_of[&a], handle_of[&b]);
    }
    let mut lengths: Vec<f64> = outline
        .iter()
        .map(|&(a, b)| mesh.vertices[a as usize].distance(mesh.vertices[b as usize]))
        .collect();
    lengths.sort_by(f64::total_cmp);
    let segs: Vec<(DVec2, DVec2)> = outline
        .iter()
        .map(|&(a, b)| {
            (
                frame.flat(mesh.vertices[a as usize]),
                frame.flat(mesh.vertices[b as usize]),
            )
        })
        .collect();
    let mut seeds = edge_layer(&segs);
    seeds.extend(seed_grid(&segs, &lengths));
    for q in seeds {
        cdt.insert(Point2::new(q.x, q.y)).ok()?;
    }
    let size = frame.size;
    let min_area = (0.25 * width).powi(2).max(1e-12 * size * size);
    let result = cdt.refine(
        RefinementParameters::<f64>::new()
            .exclude_outer_faces(true)
            .keep_constraint_edges()
            .with_angle_limit(AngleLimit::from_deg(25.))
            .with_min_required_area(min_area)
            .with_max_additional_vertices(4 * points.len() + 200),
    );
    // Splitting an outline edge would break the weld with the neighbour.
    if cdt.num_constraints() != outline.len() {
        return None;
    }
    let excluded: std::collections::HashSet<_> = result.excluded_faces.into_iter().collect();
    let first_new = mesh.vertices.len();
    let mut out = Vec::new();
    for face in cdt.inner_faces() {
        if excluded.contains(&face.fix()) {
            continue;
        }
        let mut t = [0u32; 3];
        for (k, vh) in face.vertices().iter().enumerate() {
            let index = vh.fix().index();
            t[k] = match mesh_of.get(&index) {
                Some(&i) => i,
                None => {
                    let q = vh.position();
                    let (p, _) = locate(mesh, &frame, &tris, DVec2::new(q.x, q.y));
                    mesh.vertices.push(p);
                    let i = (mesh.vertices.len() - 1) as u32;
                    mesh_of.insert(index, i);
                    i
                }
            };
        }
        // spade's faces run counterclockwise in (u, v); with u × v = normal
        // that is the region's own winding.
        let centre = face
            .positions()
            .iter()
            .fold(DVec2::ZERO, |c, q| c + DVec2::new(q.x, q.y))
            / 3.;
        let (_, polygon) = locate(mesh, &frame, &tris, centre);
        out.push((polygon, t.to_vec()));
    }
    // The new triangles have to lie on the old surface: a patch curved so
    // much that its plane's triangulation would cut corners is left alone.
    let tolerance = MAX_DEVIATION * lengths[lengths.len() / 2];
    for (_, t) in &out {
        let at = t.iter().map(|&i| mesh.vertices[i as usize]).sum::<DVec3>() / 3.;
        let (on, _) = locate(mesh, &frame, &tris, frame.flat(at));
        if (at - on).dot(frame.normal).abs() > tolerance {
            mesh.vertices.truncate(first_new);
            return None;
        }
    }
    Some(out)
}
