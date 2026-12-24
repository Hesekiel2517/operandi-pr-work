//! Cloth against itself, surface to surface: each point keeps out of the
//! triangles it doesn't belong to, and each edge out of the edges it
//! doesn't share a point with, by twice the cloth's thickness (a sheet is
//! `thickness` thick on either side, as against bodies).
//!
//! The point-to-point pass in `cloth_world.rs` alone lets a point slip
//! between two others wherever the cloth is folded tight or falls fast;
//! these two passes close that gap. Each pair is held apart along the
//! side it was on at the start of the substep (Bridson, Fedkiw and
//! Anderson 2002, "Robust Treatment of Collisions, Contact and Friction
//! for Cloth Animation", the proximity and side ideas, as position
//! projections in the XPBD manner): a point that crossed a triangle
//! within the substep is put back on the side it came from, so a fast
//! fold doesn't push it through the rest of the way.
//!
//! Pairs of one connected piece that are closer than twice the thickness
//! in the rest shape (a fine mesh whose neighbours' neighbours are nearer
//! than that) are left alone, since the cloth is meant to have them
//! there; separate pieces, such as two layers, always keep apart.
//!
//! A spatial hash over the substep's swept boxes finds the pairs, on all
//! cores; they are then projected one after another in a fixed order
//! (Gauss-Seidel), so the same input gives the same bits on any thread
//! count. Friction between layers is not there yet.
//!
//! Operandi's own code, written from the paper's geometry.

use rapier3d::math::Vector;
use rayon::prelude::*;

/// Shorter than this a distance or a weight counts as zero.
const TINY: f32 = 1.0e-9;
/// An element whose box covers more grid cells than this (one flung far
/// in a substep) isn't hashed but tried against everything.
const MAX_CELLS_PER_ELEMENT: i64 = 64;

/// Grid cells are this many mean edge lengths wide (fastest in a speed
/// probe of a 60 × 60 sheet falling in a heap: 1 and 3 were slower).
const CELL_EDGES: f32 = 2.0;
/// Elements a task of the parallel pair search takes at least.
const PER_TASK: usize = 256;

/// What the passes read about one cloth.
pub(crate) struct SelfContact<'a> {
    pub triangles: &'a [[u32; 3]],
    pub edges: &'a [(u32, u32, f32)],
    pub inv_mass: &'a [f32],
    /// The rest shape.
    pub rest: &'a [Vector],
    /// Per point, which connected piece of the cloth it is in
    /// ([`pieces`]).
    pub piece: &'a [u32],
    /// Twice the thickness: how far apart surfaces stay.
    pub gap: f32,
    /// Coulomb friction between touching layers, the cloth's own.
    pub friction: f32,
}

type Aabb = (Vector, Vector);

/// A spatial hash of boxes (after Teschner et al. 2003, "Optimized
/// Spatial Hashing for Collision Detection of Deformable Objects", as a
/// counting sort into one flat table): each element goes into the bucket
/// of every grid cell its box covers. Two boxes that overlap share a cell,
/// so they meet in a bucket; distinct cells may share a bucket too, so
/// callers test what they get and drop repeats. Elements whose box covers
/// too many cells go to `wide` instead, which every look includes.
struct Hash {
    size: f32,
    /// Per bucket, where its entries start in `entries` (and, one past
    /// the last bucket, the end).
    start: Vec<u32>,
    entries: Vec<u32>,
    wide: Vec<u32>,
}

fn cell_of(v: Vector, size: f32) -> [i64; 3] {
    [v.x, v.y, v.z].map(|c| (c / size).floor() as i64)
}

fn bucket(cell: [i64; 3], buckets: usize) -> usize {
    let h = (cell[0].wrapping_mul(92_837_111))
        ^ (cell[1].wrapping_mul(689_287_499))
        ^ (cell[2].wrapping_mul(283_923_481));
    (h.unsigned_abs() % buckets as u64) as usize
}

/// The buckets of the cells `b` covers, each once, in order; `false`
/// when that is too many cells.
fn buckets_of(b: Aabb, size: f32, buckets: usize, out: &mut Vec<usize>) -> bool {
    out.clear();
    let (lo, hi) = (cell_of(b.0, size), cell_of(b.1, size));
    let count = (0..3).map(|i| hi[i] - lo[i] + 1).product::<i64>();
    if count > MAX_CELLS_PER_ELEMENT {
        return false;
    }
    for i in lo[0]..=hi[0] {
        for j in lo[1]..=hi[1] {
            for k in lo[2]..=hi[2] {
                out.push(bucket([i, j, k], buckets));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    true
}

impl Hash {
    fn new(size: f32, boxes: &[Aabb]) -> Hash {
        let buckets = 4 * boxes.len() + 1;
        let mut pairs: Vec<(usize, u32)> = Vec::with_capacity(4 * boxes.len());
        let mut wide = Vec::new();
        let mut cells = Vec::new();
        for (i, b) in boxes.iter().enumerate() {
            if buckets_of(*b, size, buckets, &mut cells) {
                pairs.extend(cells.iter().map(|&k| (k, i as u32)));
            } else {
                wide.push(i as u32);
            }
        }
        let mut start = vec![0u32; buckets + 1];
        for &(k, _) in &pairs {
            start[k + 1] += 1;
        }
        for i in 0..buckets {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut entries = vec![0u32; pairs.len()];
        for &(k, i) in &pairs {
            entries[fill[k] as usize] = i;
            fill[k] += 1;
        }
        Hash {
            size,
            start,
            entries,
            wide,
        }
    }

    /// Calls `f` with every element that may overlap box `b` (some more
    /// than once).
    fn each_near(&self, b: Aabb, cells: &mut Vec<usize>, mut f: impl FnMut(u32)) {
        self.wide.iter().for_each(|&e| f(e));
        let buckets = self.start.len() - 1;
        if !buckets_of(b, self.size, buckets, cells) {
            self.entries.iter().for_each(|&e| f(e));
            return;
        }
        for &n in cells.iter() {
            let (from, to) = (self.start[n] as usize, self.start[n + 1] as usize);
            self.entries[from..to].iter().for_each(|&e| f(e));
        }
    }
}

/// The box around `points` at the substep's start and now, grown by `pad`.
fn swept(points: &[u32], x: &[Vector], prev: &[Vector], pad: f32) -> Aabb {
    let mut lo = Vector::splat(f32::INFINITY);
    let mut hi = Vector::splat(f32::NEG_INFINITY);
    for &p in points {
        for v in [x[p as usize], prev[p as usize]] {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    (lo - Vector::splat(pad), hi + Vector::splat(pad))
}

fn overlap(a: Aabb, b: Aabb) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}

/// A grid cell [`CELL_EDGES`] mean edges wide, and never smaller than the
/// gap.
fn cell_size(c: &SelfContact, x: &[Vector]) -> f32 {
    let mut sum = 0.0f64;
    for &(a, b, _) in c.edges {
        sum += f64::from((x[a as usize] - x[b as usize]).length());
    }
    let mean = if c.edges.is_empty() {
        0.0
    } else {
        (sum / c.edges.len() as f64) as f32
    };
    (CELL_EDGES * mean).max(c.gap).max(TINY)
}

/// Per point, the lowest point of the connected piece of cloth it is in,
/// joined along `edges`.
pub(crate) fn pieces(n: usize, edges: &[(u32, u32, f32)]) -> Vec<u32> {
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            let up = parent[parent[i as usize] as usize];
            parent[i as usize] = up;
            i = up;
        }
        i
    }
    for &(a, b, _) in edges {
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        parent[hi as usize] = lo;
    }
    (0..n as u32).map(|i| root(&mut parent, i)).collect()
}

/// Both passes for one substep: `x` now, `prev` at the substep's start.
/// `still` gathers, per point, how far it was moved only to undo an overlap
/// it already had at the substep's start ([`hold_still`]): the caller
/// takes that out of the point's velocity.
pub(crate) fn collide_surfaces(
    c: &SelfContact,
    x: &mut [Vector],
    prev: &[Vector],
    still: &mut [Vector],
) {
    if c.gap <= TINY {
        return;
    }
    let size = cell_size(c, x);
    if !c.triangles.is_empty() {
        points_against_triangles(c, x, prev, still, size);
    }
    if !c.edges.is_empty() {
        edges_against_edges(c, x, prev, still, size);
    }
}

/// The closest point to `p` on triangle `t`, as barycentric weights.
fn closest_on_triangle(p: Vector, a: Vector, b: Vector, c: Vector) -> [f32; 3] {
    // Ericson, "Real-Time Collision Detection", 5.1.5.
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    [1.0 - v - w, v, w]
}

/// The closest points of segments `p0 p1` and `q0 q1`, as the share
/// along each (Ericson 5.1.9).
fn closest_on_segments(p0: Vector, p1: Vector, q0: Vector, q1: Vector) -> (f32, f32) {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    if a <= TINY && e <= TINY {
        return (0.0, 0.0);
    }
    if a <= TINY {
        return (0.0, (f / e).clamp(0.0, 1.0));
    }
    let c = d1.dot(r);
    if e <= TINY {
        return ((-c / a).clamp(0.0, 1.0), 0.0);
    }
    let b = d1.dot(d2);
    let denom = a * e - b * b;
    let mut s = if denom > TINY {
        ((b * f - c * e) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (b * s + f) / e;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (s, t)
}

/// The share of a push that only undoes an overlap the pair already had
/// at the substep's start (`before` apart along `n` then, short of the
/// gap) is gathered in `still`; the caller moves the start positions by
/// it after the whole pass, so it adds no speed. (Moving them at once
/// would change which side later pairs in the same pass see.) Only the rest,
/// which stops the pair closing in this substep, changes their velocity.
/// Without this, layers the springs press together again every substep
/// (VBD doesn't see the self-contacts) were pushed apart every substep,
/// each push turning into speed: a heap of cloth jumped off the ground.
fn hold_still(
    still: &mut [Vector],
    c: &SelfContact,
    (ids, k): (&[u32], &[f32]),
    n: Vector,
    before: f32,
    depth: f32,
) {
    let overlap = (c.gap - before).clamp(0.0, depth);
    if overlap > 0.0 {
        separate(still, c.inv_mass, ids, k, n, overlap);
    }
}

/// Friction between the layers: how far the pair slid past each other
/// this substep (across `n`) shrinks by friction × how far they were
/// pushed apart, as against the ground. Without it a layer lying on
/// another slid off it as if oiled.
fn rub(
    x: &mut [Vector],
    prev: &[Vector],
    c: &SelfContact,
    (ids, k): (&[u32], &[f32]),
    n: Vector,
    depth: f32,
) {
    if c.friction <= 0.0 {
        return;
    }
    let mut slid = Vector::ZERO;
    for (&i, &ki) in ids.iter().zip(k) {
        slid += (x[i as usize] - prev[i as usize]) * ki;
    }
    let slide = slid - n * n.dot(slid);
    let len = slide.length();
    if len <= TINY {
        return;
    }
    let stop = (c.friction * depth).min(len);
    separate(x, c.inv_mass, ids, k, -slide / len, stop);
}

/// Moves the points `ids` with weights `k` (the constraint's gradient
/// per point, along `n`) so that `n · (sum k p)` grows by `depth`, each
/// by its inverse mass.
fn separate(x: &mut [Vector], inv_mass: &[f32], ids: &[u32], k: &[f32], n: Vector, depth: f32) {
    let mut sum = 0.0;
    for (&i, &ki) in ids.iter().zip(k) {
        sum += inv_mass[i as usize] * ki * ki;
    }
    if sum <= TINY {
        return;
    }
    let lambda = depth / sum;
    for (&i, &ki) in ids.iter().zip(k) {
        x[i as usize] += n * (lambda * ki * inv_mass[i as usize]);
    }
}

fn points_against_triangles(
    c: &SelfContact,
    x: &mut [Vector],
    prev: &[Vector],
    still: &mut [Vector],
    size: f32,
) {
    // Each point's path over the substep and each triangle's swept box,
    // both grown by half the gap: a pair that comes within the gap
    // overlaps.
    let pad = 0.5 * c.gap;
    let paths: Vec<Aabb> = (0..x.len() as u32)
        .map(|p| swept(&[p], x, prev, pad))
        .collect();
    let hash = Hash::new(size, &paths);
    // The pairs are found on all cores from the positions before any is
    // moved, each triangle's in a fixed order, then held apart one after
    // another.
    let found: Vec<Vec<u32>> = (0..c.triangles.len())
        .into_par_iter()
        .with_min_len(PER_TASK)
        .map_init(Vec::new, |cells, t| {
            let tri = c.triangles[t];
            let around = swept(&tri, x, prev, pad);
            let mut near = Vec::new();
            hash.each_near(around, cells, |p| {
                if !tri.contains(&p) && overlap(paths[p as usize], around) {
                    near.push(p);
                }
            });
            near.sort_unstable();
            near.dedup();
            near
        })
        .collect();
    for (tri, near) in c.triangles.iter().zip(&found) {
        for &p in near {
            point_triangle(c, (x, still), prev, p, *tri);
        }
    }
}

fn point_triangle(
    c: &SelfContact,
    (x, still): (&mut [Vector], &mut [Vector]),
    prev: &[Vector],
    p: u32,
    tri: [u32; 3],
) {
    let at = |v: &[Vector], i: u32| v[i as usize];
    let corners = |v: &[Vector]| (at(v, tri[0]), at(v, tri[1]), at(v, tri[2]));
    let (a, b, cc) = corners(x);
    let w = closest_on_triangle(at(x, p), a, b, cc);
    let q = a * w[0] + b * w[1] + cc * w[2];
    let now = at(x, p) - q;
    let normal = (b - a).cross(cc - a);
    if normal.length() <= TINY {
        return;
    }
    // The side of the triangle the point was on at the substep's start.
    let (pa, pb, pc) = corners(prev);
    let start = at(prev, p) - (pa * w[0] + pb * w[1] + pc * w[2]);
    let before = (pb - pa).cross(pc - pa).dot(start);
    let facing = if before.abs() > TINY {
        before
    } else {
        normal.dot(now)
    };
    let inside = w.iter().all(|&v| v > TINY);
    // Off the face (closest on its rim), held apart along the line between
    // them, as edges are: the face's normal would push a point beside the
    // triangle in its plane (a neighbour) a whole gap out of it.
    let n = if !inside {
        if start.length() > TINY {
            start.normalize()
        } else if now.length() > TINY {
            now.normalize()
        } else {
            return;
        }
    } else {
        normal.normalize() * if facing >= 0.0 { 1.0 } else { -1.0 }
    };
    let along = n.dot(now);
    if along >= c.gap {
        return;
    }
    // Within the gap, or through the triangle's face since the start
    // (the closest point inside it, not on its rim: a point that went
    // past beside the triangle is the edges' to catch).
    let travel =
        (at(x, p) - at(prev, p)).length() + (q - (pa * w[0] + pb * w[1] + pc * w[2])).length();
    let crossed = along < 0.0 && inside && now.length() <= travel + c.gap;
    if now.length() >= c.gap && !crossed {
        return;
    }
    // Meant to be this close?
    let (ra, rb, rc) = corners(c.rest);
    let joined = c.piece[p as usize] == c.piece[tri[0] as usize];
    let rw = closest_on_triangle(at(c.rest, p), ra, rb, rc);
    let near = ra * rw[0] + rb * rw[1] + rc * rw[2];
    if joined && (at(c.rest, p) - near).length() < c.gap {
        return;
    }
    let ids = [p, tri[0], tri[1], tri[2]];
    let k = [1.0, -w[0], -w[1], -w[2]];
    let depth = c.gap - along;
    separate(x, c.inv_mass, &ids, &k, n, depth);
    hold_still(still, c, (&ids, &k), n, n.dot(start), depth);
    rub(x, prev, c, (&ids, &k), n, depth);
}

fn edges_against_edges(
    c: &SelfContact,
    x: &mut [Vector],
    prev: &[Vector],
    still: &mut [Vector],
    size: f32,
) {
    let pad = 0.5 * c.gap;
    let boxes: Vec<Aabb> = (c.edges.iter())
        .map(|&(a, b, _)| swept(&[a, b], x, prev, pad))
        .collect();
    let hash = Hash::new(size, &boxes);
    let found: Vec<Vec<u32>> = (0..c.edges.len())
        .into_par_iter()
        .with_min_len(PER_TASK)
        .map_init(Vec::new, |cells, e| {
            let (a, b, _) = c.edges[e];
            let mut near = Vec::new();
            hash.each_near(boxes[e], cells, |f| {
                let (p, q, _) = c.edges[f as usize];
                let shares = p == a || p == b || q == a || q == b;
                if f as usize > e && !shares && overlap(boxes[f as usize], boxes[e]) {
                    near.push(f);
                }
            });
            near.sort_unstable();
            near.dedup();
            near
        })
        .collect();
    for (&(a, b, _), near) in c.edges.iter().zip(&found) {
        for &f in near {
            let (p, q, _) = c.edges[f as usize];
            edge_edge(c, (x, still), prev, [a, b], [p, q]);
        }
    }
}

fn edge_edge(
    c: &SelfContact,
    (x, still): (&mut [Vector], &mut [Vector]),
    prev: &[Vector],
    e: [u32; 2],
    f: [u32; 2],
) {
    let at = |v: &[Vector], i: u32| v[i as usize];
    let points = |v: &[Vector]| (at(v, e[0]), at(v, e[1]), at(v, f[0]), at(v, f[1]));
    let (p0, p1, q0, q1) = points(x);
    let (s, t) = closest_on_segments(p0, p1, q0, q1);
    let now = p0.lerp(p1, s) - q0.lerp(q1, t);
    let (b0, b1, b2, b3) = points(prev);
    let start = b0.lerp(b1, s) - b2.lerp(b3, t);
    // Within the gap, or past each other since the start of the substep
    // (no further apart now than the two moved).
    let travel = (start - now).length();
    let crossed = start.dot(now) < 0.0 && now.length() <= travel + c.gap;
    if now.length() >= c.gap && !crossed {
        return;
    }
    // Held apart along the side they were on at the start.
    let n = if start.length() > TINY {
        start.normalize()
    } else if now.length() > TINY {
        now.normalize()
    } else {
        return;
    };
    let along = n.dot(now);
    if along >= c.gap {
        return;
    }
    // Meant to be this close?
    let (r0, r1, r2, r3) = points(c.rest);
    let (rs, rt) = closest_on_segments(r0, r1, r2, r3);
    let joined = c.piece[e[0] as usize] == c.piece[f[0] as usize];
    if joined && (r0.lerp(r1, rs) - r2.lerp(r3, rt)).length() < c.gap {
        return;
    }
    let ids = [e[0], e[1], f[0], f[1]];
    let k = [1.0 - s, s, -(1.0 - t), -t];
    let depth = c.gap - along;
    separate(x, c.inv_mass, &ids, &k, n, depth);
    hold_still(still, c, (&ids, &k), n, n.dot(start), depth);
    rub(x, prev, c, (&ids, &k), n, depth);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_point_inside_a_triangle() {
        let w = closest_on_triangle(
            Vector::new(0.25, 0.25, 1.0),
            Vector::ZERO,
            Vector::X,
            Vector::Y,
        );
        assert!((w[0] - 0.5).abs() < 1e-6 && (w[1] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn closest_points_of_crossing_segments() {
        let (s, t) = closest_on_segments(
            Vector::new(-1.0, 0.0, 0.0),
            Vector::new(1.0, 0.0, 0.0),
            Vector::new(0.0, -1.0, 0.5),
            Vector::new(0.0, 1.0, 0.5),
        );
        assert!((s - 0.5).abs() < 1e-6 && (t - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_point_through_a_triangle_is_put_back() {
        let tri = [[0u32, 1, 2]];
        let rest = vec![
            Vector::new(0.0, 0.0, 0.0),
            Vector::new(1.0, 0.0, 0.0),
            Vector::new(0.0, 0.0, 1.0),
            Vector::new(0.2, 1.0, 0.2),
        ];
        let inv = vec![0.0, 0.0, 0.0, 1.0];
        let c = SelfContact {
            triangles: &tri,
            edges: &[],
            inv_mass: &inv,
            rest: &rest,
            piece: &[0; 4],
            gap: 0.01,
            friction: 0.0,
        };
        let prev = vec![rest[0], rest[1], rest[2], Vector::new(0.2, 0.05, 0.2)];
        let mut x = prev.clone();
        x[3] = Vector::new(0.2, -0.05, 0.2);
        let mut still = vec![Vector::ZERO; 4];
        collide_surfaces(&c, &mut x, &prev, &mut still);
        assert!((x[3].y - 0.01).abs() < 1e-5, "{:?}", x[3]);
    }
}
