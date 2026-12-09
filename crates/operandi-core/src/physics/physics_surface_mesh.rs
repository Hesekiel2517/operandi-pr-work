//! Particle Surface meshing (physics stage 11): a closed, smooth surface
//! around a cloud of particles, for liquids, sand and particle systems.
//!
//! Operandi's own method, written for this tool (no library):
//!
//! 1. **Field.** Every grid point near particles gets a distance-like
//!    value from the particles around it: the weighted mean position x̄ and
//!    mean radius r̄ of the particles within reach (weight
//!    `(1 - d²/R²)³`, R = reach), and the value `|x - x̄| - r̄`
//!    (the averaged-position surface of Zhu and Bridson, "Animating Sand
//!    as a Fluid", 2005). A lone particle becomes a sphere of its radius;
//!    a packed crowd becomes one flat sheet instead of a heap of balls.
//!    The grid is sparse: blocks of 8×8×8 points exist only near
//!    particles, so a splash far from the pool costs only its own blocks.
//!    The lattice is anchored at the world origin, so a still surface
//!    doesn't shimmer from frame to frame.
//! 2. **Untangling.** Where a grid cell's inside corners (or outside
//!    ones) don't touch along the cell's edges, a surface through it would
//!    pinch or put four polygons on one edge. The nearest outside corner
//!    of such a cell is moved just inside, until no cell is like that
//!    (it only ever adds inside, so it ends). The surface stays closed and
//!    every edge has two polygons; thin necks are joined, not torn.
//! 3. **Surface nets.** One point per grid cell the surface passes
//!    through, at the mean of the crossings on the cell's edges (found by
//!    linear interpolation of the field), and one quad per grid edge whose
//!    ends lie on different sides, facing out.
//! 4. **Smoothing.** Taubin passes (a shrink step, then a slightly bigger
//!    grow step) round off the grid's stair steps without shrinking the
//!    body the way plain averaging would.
//!
//! Pure geometry: no scene, no items; `physics_surface.rs` feeds it the
//! shown particles and puts the result in the scene.
use glam::DVec3;
use rayon::prelude::*;

use crate::Result;
use crate::fxhash::{FxHashMap, FxHashSet};

/// Grid points per block side.
const BLOCK: i64 = 8;
/// Grid points per block.
const BLOCK_POINTS: usize = (BLOCK * BLOCK * BLOCK) as usize;
/// Most grid points one surface may use (2^27, about 1 GB of field at
/// its worst); past it the Voxel Size is too fine for the particles.
pub const MAX_GRID_POINTS: usize = 1 << 27;
/// Taubin's shrink factor (λ) and grow factor (μ): the textbook pair,
/// μ slightly bigger than λ so a pass keeps the volume.
const TAUBIN_LAMBDA: f64 = 0.5;
const TAUBIN_MU: f64 = -0.53;

/// How the surface is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceParams {
    /// Metres: a lone particle's sphere radius at size 1.
    pub radius: f64,
    /// Metres: the grid spacing. Smaller is finer and slower.
    pub voxel_size: f64,
    /// Reach of a particle, as a multiple of its radius (more joins
    /// particles farther apart into one sheet).
    pub reach: f64,
    /// Smoothing passes over the finished surface.
    pub smoothing: u32,
}

/// A finished surface: points and outward-facing quads, in world space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceMesh {
    pub points: Vec<DVec3>,
    pub quads: Vec<[u32; 4]>,
}

/// A block's corner in grid points (multiples of `BLOCK`).
type BlockKey = [i64; 3];
/// The field of one block, x fastest.
type BlockField = Box<[f64; BLOCK_POINTS]>;

/// The sparse field: blocks of values near particles; everything else is
/// outside.
struct Field {
    h: f64,
    blocks: FxHashMap<BlockKey, BlockField>,
    /// The value of a point no block holds (well outside).
    outside: f64,
}

impl Field {
    fn at(&self, k: [i64; 3]) -> f64 {
        let key = k.map(|c| c.div_euclid(BLOCK));
        match self.blocks.get(&key) {
            Some(b) => b[local_index(k.map(|c| c.rem_euclid(BLOCK)))],
            None => self.outside,
        }
    }
    /// Sets one point, making its block (all outside) when it has none.
    fn set(&mut self, k: [i64; 3], value: f64) {
        let key = k.map(|c| c.div_euclid(BLOCK));
        let outside = self.outside;
        let block = (self.blocks)
            .entry(key)
            .or_insert_with(|| Box::new([outside; BLOCK_POINTS]));
        block[local_index(k.map(|c| c.rem_euclid(BLOCK)))] = value;
    }
    fn position(&self, k: [i64; 3]) -> DVec3 {
        DVec3::new(k[0] as f64, k[1] as f64, k[2] as f64) * self.h
    }
}

fn local_index(l: [i64; 3]) -> usize {
    (l[0] + BLOCK * (l[1] + BLOCK * l[2])) as usize
}

/// The surface around `points`, each with `sizes[i]` × `radius` as its
/// radius (`sizes` empty: all size 1). Empty when there are no points.
pub fn mesh_particles(points: &[DVec3], sizes: &[f64], p: &SurfaceParams) -> Result<SurfaceMesh> {
    check(p)?;
    let radii: Vec<f64> = (0..points.len())
        .map(|i| p.radius * sizes.get(i).copied().unwrap_or(1.0).max(0.0))
        .collect();
    let keep: Vec<usize> = (0..points.len())
        .filter(|&i| radii[i] > 0.0 && points[i].is_finite())
        .collect();
    if keep.is_empty() {
        return Ok(SurfaceMesh::default());
    }
    let mut field = build_field(points, &radii, &keep, p)?;
    untangle(&mut field);
    let mut mesh = surface_nets(&field);
    smooth(&mut mesh, p.smoothing);
    Ok(mesh)
}

fn check(p: &SurfaceParams) -> Result<()> {
    if !(p.radius.is_finite() && p.radius > 0.0) {
        return Err("Particle Radius must be above 0".into());
    }
    if !(p.voxel_size.is_finite() && p.voxel_size > 0.0) {
        return Err("Voxel Size must be above 0".into());
    }
    if !(p.reach.is_finite() && p.reach >= 1.0) {
        return Err("Reach must be at least 1".into());
    }
    Ok(())
}

/// Particles binned by the block they sit in.
fn bin(points: &[DVec3], keep: &[usize], h: f64) -> FxHashMap<BlockKey, Vec<u32>> {
    let mut bins: FxHashMap<BlockKey, Vec<u32>> = FxHashMap::default();
    let block = h * BLOCK as f64;
    for &i in keep {
        let q = points[i] / block;
        let key = [q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64];
        bins.entry(key).or_default().push(i as u32);
    }
    bins
}

fn build_field(
    points: &[DVec3],
    radii: &[f64],
    keep: &[usize],
    p: &SurfaceParams,
) -> Result<Field> {
    let h = p.voxel_size;
    let max_reach = keep.iter().map(|&i| radii[i]).fold(0.0, f64::max) * p.reach;
    let bins = bin(points, keep, h);
    // Blocks a particle can touch, plus one grid step so every cell with an
    // inside corner has its lowest corner in a block (surface_nets walks
    // cells by their lowest corner).
    let span = ((max_reach + 2.0 * h) / (h * BLOCK as f64)).ceil() as i64;
    let mut targets: FxHashSet<BlockKey> = FxHashSet::default();
    for key in bins.keys() {
        for dz in -span..=span {
            for dy in -span..=span {
                for dx in -span..=span {
                    targets.insert([key[0] + dx, key[1] + dy, key[2] + dz]);
                }
            }
            if targets.len() * BLOCK_POINTS > MAX_GRID_POINTS {
                return Err(too_fine());
            }
        }
    }
    let targets: Vec<BlockKey> = targets.into_iter().collect();
    let ctx = Splat {
        points,
        radii,
        reach: p.reach,
        h,
        bins: &bins,
        span,
        outside: max_reach,
    };
    let blocks: FxHashMap<BlockKey, BlockField> = targets
        .par_iter()
        .filter_map(|&key| ctx.block(key).map(|b| (key, b)))
        .collect();
    Ok(Field {
        h,
        blocks,
        outside: max_reach,
    })
}

fn too_fine() -> String {
    "Voxel Size is too small for these particles: raise it".into()
}

/// What filling one block needs.
struct Splat<'a> {
    points: &'a [DVec3],
    radii: &'a [f64],
    reach: f64,
    h: f64,
    bins: &'a FxHashMap<BlockKey, Vec<u32>>,
    span: i64,
    outside: f64,
}

impl Splat<'_> {
    /// The field of the block at `key`; `None` when no particle reaches it.
    fn block(&self, key: BlockKey) -> Option<BlockField> {
        // Weight, weighted position and weighted radius per point.
        let mut w = [0.0f64; BLOCK_POINTS];
        let mut wp = [DVec3::ZERO; BLOCK_POINTS];
        let mut wr = [0.0f64; BLOCK_POINTS];
        let base = key.map(|c| c * BLOCK);
        let mut any = false;
        for dz in -self.span..=self.span {
            for dy in -self.span..=self.span {
                for dx in -self.span..=self.span {
                    let Some(list) = self.bins.get(&[key[0] + dx, key[1] + dy, key[2] + dz]) else {
                        continue;
                    };
                    for &i in list {
                        let i = i as usize;
                        any |= self.add(base, i, (&mut w, &mut wp, &mut wr));
                    }
                }
            }
        }
        if !any {
            return None;
        }
        let mut out: BlockField = Box::new([self.outside; BLOCK_POINTS]);
        for z in 0..BLOCK {
            for y in 0..BLOCK {
                for x in 0..BLOCK {
                    let n = local_index([x, y, z]);
                    if w[n] <= 0.0 {
                        continue;
                    }
                    let at = DVec3::new(
                        (base[0] + x) as f64,
                        (base[1] + y) as f64,
                        (base[2] + z) as f64,
                    ) * self.h;
                    out[n] = (at - wp[n] / w[n]).length() - wr[n] / w[n];
                }
            }
        }
        Some(out)
    }

    /// Adds particle `i`'s weights to the block whose first point is
    /// `base`; whether it reached any point.
    fn add(
        &self,
        base: [i64; 3],
        i: usize,
        (w, wp, wr): (
            &mut [f64; BLOCK_POINTS],
            &mut [DVec3; BLOCK_POINTS],
            &mut [f64; BLOCK_POINTS],
        ),
    ) -> bool {
        let p = self.points[i];
        let r = self.radii[i];
        let reach = r * self.reach;
        let lo = (p - reach) / self.h;
        let hi = (p + reach) / self.h;
        let range = |a: usize| {
            let from = (lo[a].ceil() as i64).max(base[a]) - base[a];
            let to = (hi[a].floor() as i64).min(base[a] + BLOCK - 1) - base[a];
            from..=to
        };
        let (rx, ry, rz) = (range(0), range(1), range(2));
        if rx.is_empty() || ry.is_empty() || rz.is_empty() {
            return false;
        }
        let inv = 1.0 / (reach * reach);
        let mut hit = false;
        for z in rz {
            for y in ry.clone() {
                for x in rx.clone() {
                    let at = DVec3::new(
                        (base[0] + x) as f64,
                        (base[1] + y) as f64,
                        (base[2] + z) as f64,
                    ) * self.h;
                    let s = (at - p).length_squared() * inv;
                    if s >= 1.0 {
                        continue;
                    }
                    let k = (1.0 - s).powi(3);
                    let n = local_index([x, y, z]);
                    w[n] += k;
                    wp[n] += p * k;
                    wr[n] += r * k;
                    hit = true;
                }
            }
        }
        hit
    }
}

/// The 8 corners of a cell, as offsets from its lowest corner (bit 0 x,
/// bit 1 y, bit 2 z).
const CORNERS: [[i64; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];
/// The 12 edges of a cell, as pairs of corner numbers.
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

fn add3(a: [i64; 3], b: [i64; 3]) -> [i64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Where the surface crosses the cell with lowest corner `k`: the mean of
/// its edge crossings; `None` when the cell is all inside or all outside.
fn cell_point(field: &Field, k: [i64; 3]) -> Option<DVec3> {
    let v: [f64; 8] = CORNERS.map(|c| field.at(add3(k, c)));
    let inside = v.iter().filter(|&&x| x < 0.0).count();
    if inside == 0 || inside == 8 {
        return None;
    }
    let mut sum = DVec3::ZERO;
    let mut n = 0.0;
    for (a, b) in EDGES {
        if (v[a] < 0.0) == (v[b] < 0.0) {
            continue;
        }
        let t = v[a] / (v[a] - v[b]);
        let pa = field.position(add3(k, CORNERS[a]));
        let pb = field.position(add3(k, CORNERS[b]));
        sum += pa + (pb - pa) * t;
        n += 1.0;
    }
    Some(sum / n)
}

fn block_points(key: BlockKey) -> impl Iterator<Item = [i64; 3]> {
    let base = key.map(|c| c * BLOCK);
    (0..BLOCK).flat_map(move |z| {
        (0..BLOCK)
            .flat_map(move |y| (0..BLOCK).map(move |x| [base[0] + x, base[1] + y, base[2] + z]))
    })
}

/// The blocks whose points are the lowest corners of every cell that
/// touches the field: the field's blocks and the ones just below them,
/// sorted so the same particles always give the same numbering.
fn cell_blocks(field: &Field) -> Vec<BlockKey> {
    let mut keys: FxHashSet<BlockKey> = FxHashSet::default();
    for key in field.blocks.keys() {
        for c in CORNERS {
            keys.insert([key[0] - c[0], key[1] - c[1], key[2] - c[2]]);
        }
    }
    let mut keys: Vec<BlockKey> = keys.into_iter().collect();
    keys.sort_unstable();
    keys
}

/// Whether the corners in `mask` (bit n: corner n) fall apart into more
/// than one group along the cell's edges.
fn split(mask: u8) -> bool {
    let Some(first) = (0..8).find(|&n| mask & (1 << n) != 0) else {
        return false;
    };
    let mut reached = 1u8 << first;
    loop {
        let mut next = reached;
        for (a, b) in EDGES {
            if reached & (1 << a) != 0 && mask & (1 << b) != 0 {
                next |= 1 << b;
            }
            if reached & (1 << b) != 0 && mask & (1 << a) != 0 {
                next |= 1 << a;
            }
        }
        if next == reached {
            return reached != mask;
        }
        reached = next;
    }
}

/// For each of the 256 inside patterns of a cell, whether the surface
/// through it would pinch (insides or outsides in several groups).
fn tangled_table() -> [bool; 256] {
    let mut t = [false; 256];
    for (mask, slot) in t.iter_mut().enumerate() {
        let inside = mask as u8;
        *slot = split(inside) || split(!inside);
    }
    t
}

/// How far inside a moved corner is put, as a share of the voxel: enough
/// to count as inside, too little to move the surface visibly.
const NUDGE: f64 = 1.0e-6;

/// Moves outside corners of tangled cells just inside until none is left
/// (step 2 in the module notes).
fn untangle(field: &mut Field) {
    let table = tangled_table();
    let nudge = -NUDGE * field.h;
    loop {
        let keys = cell_blocks(field);
        let f: &Field = field;
        let flips: Vec<[i64; 3]> = keys
            .par_iter()
            .flat_map_iter(|&key| {
                block_points(key)
                    .filter_map(|k| {
                        let v: [f64; 8] = CORNERS.map(|c| f.at(add3(k, c)));
                        let mask = (0..8).fold(0u8, |m, n| m | (u8::from(v[n] < 0.0) << n));
                        if !table[mask as usize] {
                            return None;
                        }
                        // The outside corner nearest the surface.
                        let n = (0..8)
                            .filter(|&n| v[n] >= 0.0)
                            .min_by(|&a, &b| v[a].total_cmp(&v[b]))?;
                        Some(add3(k, CORNERS[n]))
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        if flips.is_empty() {
            return;
        }
        for k in flips {
            field.set(k, nudge);
        }
    }
}

fn surface_nets(field: &Field) -> SurfaceMesh {
    // Cells and edges are walked from their lowest corner.
    let keys = cell_blocks(field);
    let found: Vec<Vec<([i64; 3], DVec3)>> = keys
        .par_iter()
        .map(|&key| {
            block_points(key)
                .filter_map(|k| Some((k, cell_point(field, k)?)))
                .collect()
        })
        .collect();
    let mut index: FxHashMap<[i64; 3], u32> = FxHashMap::default();
    let mut points = Vec::new();
    for (k, at) in found.into_iter().flatten() {
        index.insert(k, points.len() as u32);
        points.push(at);
    }
    let index = &index;
    let quads: Vec<[u32; 4]> = keys
        .par_iter()
        .flat_map_iter(|&key| {
            block_points(key)
                .flat_map(|k| (0..3).filter_map(move |a| edge_quad(field, index, k, a)))
                .collect::<Vec<_>>()
        })
        .collect();
    SurfaceMesh { points, quads }
}

/// The quad around the grid edge from `k` along axis `a`, facing from
/// inside to outside; `None` when the edge doesn't cross the surface.
fn edge_quad(
    field: &Field,
    index: &FxHashMap<[i64; 3], u32>,
    k: [i64; 3],
    a: usize,
) -> Option<[u32; 4]> {
    let mut e = [0; 3];
    e[a] = 1;
    let start_in = field.at(k) < 0.0;
    if start_in == (field.at(add3(k, e)) < 0.0) {
        return None;
    }
    let (u, v) = ((a + 1) % 3, (a + 2) % 3);
    let cell = |du: i64, dv: i64| {
        let mut c = k;
        c[u] -= du;
        c[v] -= dv;
        index.get(&c).copied()
    };
    // Counter-clockwise seen from +a: the normal points along +a.
    let quad = [cell(1, 1)?, cell(0, 1)?, cell(0, 0)?, cell(1, 0)?];
    Some(if start_in {
        quad
    } else {
        [quad[0], quad[3], quad[2], quad[1]]
    })
}

/// `passes` Taubin smoothing passes over the points, along the quads'
/// edges.
fn smooth(mesh: &mut SurfaceMesh, passes: u32) {
    if passes == 0 || mesh.points.is_empty() {
        return;
    }
    let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); mesh.points.len()];
    for q in &mesh.quads {
        for j in 0..4 {
            let (a, b) = (q[j], q[(j + 1) % 4]);
            neighbours[a as usize].push(b);
            neighbours[b as usize].push(a);
        }
    }
    for list in &mut neighbours {
        list.sort_unstable();
        list.dedup();
    }
    for _ in 0..passes {
        for factor in [TAUBIN_LAMBDA, TAUBIN_MU] {
            let old = &mesh.points;
            let new: Vec<DVec3> = (0..old.len())
                .into_par_iter()
                .map(|i| {
                    let list = &neighbours[i];
                    if list.is_empty() {
                        return old[i];
                    }
                    let mean =
                        list.iter().map(|&j| old[j as usize]).sum::<DVec3>() / list.len() as f64;
                    old[i] + (mean - old[i]) * factor
                })
                .collect();
            mesh.points = new;
        }
    }
}
