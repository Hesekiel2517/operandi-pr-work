//! Particle Surface, steps 2 and 3 (physics_surface_mesh.rs has the
//! method): untangling the field and building the surface nets from it.
//!
//! Both walk the grid one block at a time. Each block first copies its own
//! values and the next block's first layer on its +X, +Y and +Z sides into
//! a 9×9×9 window, so every cell whose lowest corner is in the block reads
//! its eight corners from one array instead of looking blocks up per
//! corner. That lookup was most of the time of a surface before
//! (2026-12-09: 1.8 s of 2 s for 128,000 particles).
use glam::DVec3;
use rayon::prelude::*;

use crate::fxhash::{FxHashMap, FxHashSet};
use crate::physics::physics_surface_mesh::SurfaceMesh;

/// Grid points per block side.
pub(crate) const BLOCK: i64 = 8;
/// Grid points per block.
pub(crate) const BLOCK_POINTS: usize = (BLOCK * BLOCK * BLOCK) as usize;
/// Points per side of a block's window: the block and one more layer.
const WIN: i64 = BLOCK + 1;
const WIN_POINTS: usize = (WIN * WIN * WIN) as usize;
/// Marks a cell without a surface point.
const NO_POINT: u32 = u32::MAX;
/// How far inside a moved corner is put, as a share of the voxel: enough
/// to count as inside, too little to move the surface visibly.
const NUDGE: f64 = 1.0e-6;

/// A block's corner in grid points (multiples of `BLOCK`).
pub(crate) type BlockKey = [i64; 3];
/// The field of one block, x fastest.
pub(crate) type BlockField = Box<[f64; BLOCK_POINTS]>;

/// The sparse field: blocks of values near particles; everything else is
/// outside.
pub(crate) struct Field {
    pub(crate) h: f64,
    pub(crate) blocks: FxHashMap<BlockKey, BlockField>,
    /// The value of a point no block holds (well outside).
    pub(crate) outside: f64,
}

pub(crate) fn local_index(l: [i64; 3]) -> usize {
    (l[0] + BLOCK * (l[1] + BLOCK * l[2])) as usize
}

fn window_index(l: [i64; 3]) -> usize {
    (l[0] + WIN * (l[1] + WIN * l[2])) as usize
}

fn block_of(k: [i64; 3]) -> BlockKey {
    k.map(|c| c.div_euclid(BLOCK))
}

impl Field {
    /// Sets one point, making its block (all outside) when it has none.
    fn set(&mut self, k: [i64; 3], value: f64) {
        let outside = self.outside;
        let block = (self.blocks)
            .entry(block_of(k))
            .or_insert_with(|| Box::new([outside; BLOCK_POINTS]));
        block[local_index(k.map(|c| c.rem_euclid(BLOCK)))] = value;
    }

    /// The values at the block's points and one layer past its +X, +Y and
    /// +Z sides, `WIN` per side, x fastest.
    fn window(&self, key: BlockKey) -> Box<[f64; WIN_POINTS]> {
        let mut near: [Option<&BlockField>; 8] = [None; 8];
        for (n, slot) in near.iter_mut().enumerate() {
            let d = [(n & 1) as i64, ((n >> 1) & 1) as i64, ((n >> 2) & 1) as i64];
            *slot = self
                .blocks
                .get(&[key[0] + d[0], key[1] + d[1], key[2] + d[2]]);
        }
        let mut w = Box::new([self.outside; WIN_POINTS]);
        for z in 0..WIN {
            for y in 0..WIN {
                for x in 0..WIN {
                    let n = (x / BLOCK + 2 * (y / BLOCK) + 4 * (z / BLOCK)) as usize;
                    if let Some(b) = near[n] {
                        w[window_index([x, y, z])] =
                            b[local_index([x % BLOCK, y % BLOCK, z % BLOCK])];
                    }
                }
            }
        }
        w
    }
}

/// The 8 corners of a cell, as offsets from its lowest corner (bit 0 x,
/// bit 1 y, bit 2 z).
pub(crate) const CORNERS: [[i64; 3]; 8] = [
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

/// The cells of a block, as offsets inside it, x fastest.
fn cells() -> impl Iterator<Item = [i64; 3]> {
    (0..BLOCK).flat_map(|z| (0..BLOCK).flat_map(move |y| (0..BLOCK).map(move |x| [x, y, z])))
}

/// The corner values of the cell at offset `l` in a window.
fn corners(w: &[f64; WIN_POINTS], l: [i64; 3]) -> [f64; 8] {
    CORNERS.map(|c| w[window_index(add3(l, c))])
}

fn inside_mask(v: &[f64; 8]) -> u8 {
    (0..8).fold(0u8, |m, n| m | (u8::from(v[n] < 0.0) << n))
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

/// The points to move inside in the block at `key`: per tangled cell, its
/// outside corner nearest the surface.
fn block_flips(field: &Field, key: BlockKey, table: &[bool; 256]) -> Vec<[i64; 3]> {
    let w = field.window(key);
    let base = key.map(|c| c * BLOCK);
    cells()
        .filter_map(|l| {
            let v = corners(&w, l);
            if !table[inside_mask(&v) as usize] {
                return None;
            }
            let n = (0..8)
                .filter(|&n| v[n] >= 0.0)
                .min_by(|&a, &b| v[a].total_cmp(&v[b]))?;
            Some(add3(add3(base, l), CORNERS[n]))
        })
        .collect()
}

/// Moves outside corners of tangled cells just inside until none is left
/// (step 2 in physics_surface_mesh.rs). After the first pass only the
/// blocks around moved points are looked at again.
pub(crate) fn untangle(field: &mut Field) {
    let table = tangled_table();
    let nudge = -NUDGE * field.h;
    let mut todo = cell_blocks(field);
    while !todo.is_empty() {
        let f: &Field = field;
        let flips: Vec<[i64; 3]> = todo
            .par_iter()
            .flat_map_iter(|&key| block_flips(f, key, &table))
            .collect();
        let mut next: FxHashSet<BlockKey> = FxHashSet::default();
        for k in flips {
            field.set(k, nudge);
            for c in CORNERS {
                next.insert(block_of([k[0] - c[0], k[1] - c[1], k[2] - c[2]]));
            }
        }
        todo = next.into_iter().collect();
        todo.sort_unstable();
    }
}

/// Where the surface crosses a cell with these corner values: the mean of
/// its edge crossings, as an offset in voxels from its lowest corner;
/// `None` when the cell is all inside or all outside.
fn cell_point(v: &[f64; 8]) -> Option<DVec3> {
    let mask = inside_mask(v);
    if mask == 0 || mask == u8::MAX {
        return None;
    }
    let mut sum = DVec3::ZERO;
    let mut n = 0.0;
    for (a, b) in EDGES {
        if (v[a] < 0.0) == (v[b] < 0.0) {
            continue;
        }
        let t = v[a] / (v[a] - v[b]);
        let pa = DVec3::from_array(CORNERS[a].map(|c| c as f64));
        let pb = DVec3::from_array(CORNERS[b].map(|c| c as f64));
        sum += pa + (pb - pa) * t;
        n += 1.0;
    }
    Some(sum / n)
}

/// Surface point numbers per cell of a block (`NO_POINT` where none).
type BlockPoints = Box<[u32; BLOCK_POINTS]>;

/// Step 3: one point per cell the surface crosses, one quad per grid edge
/// it crosses.
pub(crate) fn surface_nets(field: &Field) -> SurfaceMesh {
    let keys = cell_blocks(field);
    let found: Vec<Vec<(usize, DVec3)>> = keys
        .par_iter()
        .map(|&key| {
            let w = field.window(key);
            let base = DVec3::from_array(key.map(|c| (c * BLOCK) as f64));
            cells()
                .filter_map(|l| {
                    let at = cell_point(&corners(&w, l))?;
                    let l_at = DVec3::from_array(l.map(|c| c as f64));
                    Some((local_index(l), (base + l_at + at) * field.h))
                })
                .collect()
        })
        .collect();
    let mut index: FxHashMap<BlockKey, BlockPoints> = FxHashMap::default();
    let mut points = Vec::new();
    for (key, list) in keys.iter().zip(found) {
        if list.is_empty() {
            continue;
        }
        let mut numbers: BlockPoints = Box::new([NO_POINT; BLOCK_POINTS]);
        for (n, at) in list {
            numbers[n] = points.len() as u32;
            points.push(at);
        }
        index.insert(*key, numbers);
    }
    let index = &index;
    let quads: Vec<[u32; 4]> = keys
        .par_iter()
        .flat_map_iter(|&key| block_quads(field, index, key))
        .collect();
    SurfaceMesh { points, quads }
}

/// The surface point of the cell whose lowest corner is `k`.
fn point_of(index: &FxHashMap<BlockKey, BlockPoints>, k: [i64; 3]) -> Option<u32> {
    let n = index.get(&block_of(k))?[local_index(k.map(|c| c.rem_euclid(BLOCK)))];
    (n != NO_POINT).then_some(n)
}

/// The quads around the grid edges that start at the block's points.
fn block_quads(
    field: &Field,
    index: &FxHashMap<BlockKey, BlockPoints>,
    key: BlockKey,
) -> Vec<[u32; 4]> {
    let w = field.window(key);
    let base = key.map(|c| c * BLOCK);
    let mut out = Vec::new();
    for l in cells() {
        let start_in = w[window_index(l)] < 0.0;
        for a in 0..3 {
            let mut e = [0; 3];
            e[a] = 1;
            if start_in == (w[window_index(add3(l, e))] < 0.0) {
                continue;
            }
            if let Some(q) = edge_quad(index, add3(base, l), a, start_in) {
                out.push(q);
            }
        }
    }
    out
}

/// The quad around the grid edge from `k` along axis `a`, facing from
/// inside to outside.
fn edge_quad(
    index: &FxHashMap<BlockKey, BlockPoints>,
    k: [i64; 3],
    a: usize,
    start_in: bool,
) -> Option<[u32; 4]> {
    let (u, v) = ((a + 1) % 3, (a + 2) % 3);
    let cell = |du: i64, dv: i64| {
        let mut c = k;
        c[u] -= du;
        c[v] -= dv;
        point_of(index, c)
    };
    // Counter-clockwise seen from +a: the normal points along +a.
    let quad = [cell(1, 1)?, cell(0, 1)?, cell(0, 0)?, cell(1, 0)?];
    Some(if start_in {
        quad
    } else {
        [quad[0], quad[3], quad[2], quad[1]]
    })
}
