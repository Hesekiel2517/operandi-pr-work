//! A multigrid preconditioner for the smoke's pressure solve (stage 9).
//!
//! Conjugate gradients preconditioned with one multigrid V-cycle (MGPCG),
//! as in McAdams, Sifakis and Teran 2010 ("A Parallel Multigrid Poisson
//! Solver for Fluids Simulation on Large Grids"). Their point, and the
//! reason it is here: the iteration count hardly grows with the grid, where
//! an incomplete Cholesky one keeps growing with it.
//!
//! The coarse grids differ from theirs: each coarse voxel is the sum of
//! its 2×2×2 fine voxels (piecewise-constant aggregation), and its matrix
//! is the Galerkin product `Pᵀ A P` scaled by [`COARSE_SCALE`] (Braess
//! 1995, "Towards algebraic multigrid for elliptic problems of second
//! order"). That handles solid voxels, closed walls and open (zero
//! pressure) walls without special cases: they are all already in the
//! fine matrix. The smoother is red-black Gauss-Seidel, run red then black
//! on the way down and black then red on the way up, and the coarsest grid
//! gets a fixed number of such symmetric sweeps, so the whole cycle is a
//! fixed symmetric positive linear operator, which CG needs.
//!
//! Like McAdams et al. the cycle works in f32 (the outer CG stays f64):
//! it only has to point CG the right way, and half the bytes make it about
//! twice as fast. Every pass works a Z layer per task; a Gauss-Seidel pass
//! writes only voxels of one colour and reads only the other, so the
//! result is the same bit for bit whatever the thread count. The values
//! sit in relaxed atomics so threads may read a neighbouring layer while
//! its other colour is written; on common CPUs those are plain loads and
//! stores.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use rayon::prelude::*;

/// Aggregation makes the coarse matrix about twice too stiff for smooth
/// errors; scaling it by a half makes up for it (Braess 1995).
const COARSE_SCALE: f32 = 0.5;
/// Stop coarsening once a grid has at most this many voxels.
const COARSEST_CELLS: usize = 512;
/// Red-black sweeps before and after the coarse correction.
pub(crate) const SMOOTHING: usize = 2;
/// Symmetric sweep pairs on the coarsest grid.
pub(crate) const COARSEST_SWEEPS: usize = 20;
/// Grids smaller than this run on one thread: handing out the layers
/// would cost more than the work.
const PARALLEL_FROM: usize = 32 * 1024;

/// Runs `f(k, layer k of out)` over the Z layers, on the machine's threads
/// for big grids. Each call writes only its own layer, so the result is
/// the same either way.
fn for_layers<T: Send>(out: &mut [T], layer: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if out.len() < PARALLEL_FROM {
        out.chunks_mut(layer).enumerate().for_each(|(k, o)| f(k, o));
    } else {
        out.par_chunks_mut(layer)
            .enumerate()
            .for_each(|(k, o)| f(k, o));
    }
}

/// The same for a pass that writes through `x`'s atomics: `f(k)` per layer.
fn each_layer(layers: usize, cells: usize, f: impl Fn(usize) + Sync) {
    if cells < PARALLEL_FROM {
        (0..layers).for_each(f);
    } else {
        (0..layers).into_par_iter().for_each(&f);
    }
}

#[inline]
fn load(x: &[AtomicU32], c: usize) -> f32 {
    f32::from_bits(x[c].load(Relaxed))
}

#[inline]
fn store(x: &[AtomicU32], c: usize, v: f32) {
    x[c].store(v.to_bits(), Relaxed);
}

fn zeros(n: usize) -> Vec<AtomicU32> {
    (0..n).map(|_| AtomicU32::new(0)).collect()
}

/// One grid of the hierarchy: a symmetric 7-point matrix.
#[derive(Debug)]
struct Level {
    n: [usize; 3],
    /// Per voxel the matrix's diagonal (zero for a voxel without an
    /// unknown), then `-A(c, c + axis)` for x, y and z: the weight of the
    /// link to the next voxel that way (zero for none). Kept together so
    /// a voxel's row is one 16-byte read.
    rows: Vec<[f32; 4]>,
}

impl Level {
    fn stride(&self) -> [usize; 3] {
        [1, self.n[0], self.n[0] * self.n[1]]
    }

    fn layer(&self) -> usize {
        (self.n[0] * self.n[1]).max(1)
    }

    fn cells(&self) -> usize {
        self.n[0] * self.n[1] * self.n[2]
    }

    /// `Σ weight × x[neighbour]` over the voxel's six links. `edges`
    /// says which of the six neighbours exist (−x, +x, −y, +y, −z, +z);
    /// the callers work it out once per row for y and z.
    #[inline(always)]
    fn neighbours(&self, c: usize, edges: [bool; 6], x: &[AtomicU32]) -> f32 {
        let [_, sy, sz] = self.stride();
        let row = self.rows[c];
        let mut sum = 0.0;
        if edges[0] {
            sum += self.rows[c - 1][1] * load(x, c - 1);
        }
        if edges[1] {
            sum += row[1] * load(x, c + 1);
        }
        if edges[2] {
            sum += self.rows[c - sy][2] * load(x, c - sy);
        }
        if edges[3] {
            sum += row[2] * load(x, c + sy);
        }
        if edges[4] {
            sum += self.rows[c - sz][3] * load(x, c - sz);
        }
        if edges[5] {
            sum += row[3] * load(x, c + sz);
        }
        sum
    }

    /// Which neighbours voxel `(i, j, k)` has, in [`Level::neighbours`]'
    /// order.
    #[inline(always)]
    fn edges(&self, i: usize, j: usize, k: usize) -> [bool; 6] {
        let n = self.n;
        [
            i > 0,
            i + 1 < n[0],
            j > 0,
            j + 1 < n[1],
            k > 0,
            k + 1 < n[2],
        ]
    }

    /// `r = b - A x`.
    fn residual(&self, b: &[f32], x: &[AtomicU32], r: &mut [f32]) {
        let layer = self.layer();
        let n = self.n;
        for_layers(r, layer, |k, out| {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let local = i + n[0] * j;
                    let c = k * layer + local;
                    let d = self.rows[c][0];
                    out[local] = if d > 0.0 {
                        b[c] - d * load(x, c) + self.neighbours(c, self.edges(i, j, k), x)
                    } else {
                        0.0
                    };
                }
            }
        });
    }

    /// One Gauss-Seidel pass over the voxels of one colour
    /// (`(i + j + k) % 2`). They only read voxels of the other colour, so
    /// all of them can be worked at once.
    fn sweep(&self, colour: usize, b: &[f32], x: &[AtomicU32]) {
        let layer = self.layer();
        let n = self.n;
        each_layer(n[2], self.cells(), |k| {
            for j in 0..n[1] {
                let first = (colour + j + k) % 2;
                for i in (first..n[0]).step_by(2) {
                    let c = k * layer + i + n[0] * j;
                    let d = self.rows[c][0];
                    if d > 0.0 {
                        store(
                            x,
                            c,
                            (b[c] + self.neighbours(c, self.edges(i, j, k), x)) / d,
                        );
                    }
                }
            }
        });
    }

    /// The next coarser grid: each voxel the sum of its 2×2×2 children,
    /// with the scaled Galerkin matrix.
    fn coarsen(&self) -> Level {
        let n = self.n;
        let nc = n.map(|v| v.div_ceil(2));
        let cells = nc[0] * nc[1] * nc[2];
        let s = self.stride();
        let layer = (nc[0] * nc[1]).max(1);
        // Each coarse layer reads its two fine layers only.
        let layers: Vec<Vec<[f32; 4]>> = (0..nc[2])
            .into_par_iter()
            .map(|kc| {
                let mut rows = vec![[0.0f32; 4]; layer];
                for k in 2 * kc..(2 * kc + 2).min(n[2]) {
                    for j in 0..n[1] {
                        for i in 0..n[0] {
                            let row = self.rows[i + s[1] * j + s[2] * k];
                            if row[0] <= 0.0 {
                                continue;
                            }
                            let ijk = [i, j, k];
                            let to = &mut rows[i / 2 + nc[0] * (j / 2)];
                            to[0] += row[0];
                            for a in 0..3 {
                                let w = row[a + 1];
                                if w == 0.0 {
                                    continue;
                                }
                                if ijk[a] % 2 == 0 {
                                    // Both ends in the same coarse voxel:
                                    // the two off-diagonal entries fold
                                    // onto its diagonal.
                                    to[0] -= 2.0 * w;
                                } else {
                                    to[a + 1] += w;
                                }
                            }
                        }
                    }
                }
                layer_rows_scaled(rows)
            })
            .collect();
        let mut rows = Vec::with_capacity(cells);
        for l in layers {
            rows.extend(l);
        }
        Level { n: nc, rows }
    }

    /// `out = Pᵀ fine`: each coarse voxel the sum of its children.
    fn restrict(&self, coarse: &Level, fine: &[f32], out: &mut [f32]) {
        let n = self.n;
        let nc = coarse.n;
        let layer = self.layer();
        for_layers(out, coarse.layer(), |kc, out| {
            out.fill(0.0);
            for k in 2 * kc..(2 * kc + 2).min(n[2]) {
                for j in 0..n[1] {
                    for i in 0..n[0] {
                        out[i / 2 + nc[0] * (j / 2)] += fine[i + n[0] * j + layer * k];
                    }
                }
            }
        });
    }

    /// `x += P coarse`: each fine voxel with an unknown gets its parent's
    /// value.
    fn prolong_add(&self, coarse: &Level, values: &[AtomicU32], x: &[AtomicU32]) {
        let n = self.n;
        let nc = coarse.n;
        let layer = self.layer();
        let clayer = coarse.layer();
        each_layer(n[2], self.cells(), |k| {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let c = i + n[0] * j + layer * k;
                    if self.rows[c][0] > 0.0 {
                        let add = load(values, i / 2 + nc[0] * (j / 2) + clayer * (k / 2));
                        store(x, c, load(x, c) + add);
                    }
                }
            }
        });
    }
}

/// A coarse layer's rows times [`COARSE_SCALE`]. Every weight is a small
/// whole number times a power of two, so the sums before were exact.
fn layer_rows_scaled(mut rows: Vec<[f32; 4]>) -> Vec<[f32; 4]> {
    for row in &mut rows {
        for v in row.iter_mut() {
            *v *= COARSE_SCALE;
        }
    }
    rows
}

/// Work vectors for one level, kept between cycles.
struct Scratch {
    b: Vec<f32>,
    x: Vec<AtomicU32>,
    r: Vec<f32>,
}

/// The hierarchy, built once per pressure solve.
pub(crate) struct Multigrid {
    levels: Vec<Level>,
    scratch: Vec<Scratch>,
}

impl Multigrid {
    /// From the fine matrix: per voxel its diagonal (zero without an
    /// unknown) and its weights to the next voxel along x, y and z.
    pub fn new(n: [usize; 3], rows: Vec<[f32; 4]>) -> Multigrid {
        let mut levels = vec![Level { n, rows }];
        loop {
            let last = &levels[levels.len() - 1];
            if last.cells() <= COARSEST_CELLS || last.n.iter().all(|&v| v <= 2) {
                break;
            }
            let next = last.coarsen();
            levels.push(next);
        }
        let scratch = levels
            .iter()
            .map(|l| {
                let c = l.cells();
                Scratch {
                    b: vec![0.0; c],
                    x: zeros(c),
                    r: vec![0.0; c],
                }
            })
            .collect();
        Multigrid { levels, scratch }
    }

    /// Each level's voxels and rows (diagonal, then the weights to the
    /// next voxel along x, y and z), finest first; the graphics card runs
    /// the same cycle on them (`smoke_gpu_pressure.rs`).
    #[cfg(feature = "gpu")]
    pub fn levels(&self) -> impl Iterator<Item = ([usize; 3], &[[f32; 4]])> {
        self.levels.iter().map(|l| (l.n, l.rows.as_slice()))
    }

    /// `z = M⁻¹ r`: one V-cycle from zero.
    pub fn apply(&mut self, r: &[f64], z: &mut [f64]) {
        let first = &mut self.scratch[0];
        first
            .b
            .par_iter_mut()
            .zip(r.par_iter())
            .for_each(|(b, &r)| *b = r as f32);
        cycle(&self.levels, &mut self.scratch);
        let x = &self.scratch[0].x;
        z.par_iter_mut()
            .enumerate()
            .for_each(|(c, z)| *z = f64::from(load(x, c)));
    }
}

/// One V-cycle from zero on `levels[0]`; `scratch[0]` is its work space,
/// the rest the coarser levels'.
fn cycle(levels: &[Level], scratch: &mut [Scratch]) {
    let (Some((level, coarser)), Some((s, below))) =
        (levels.split_first(), scratch.split_first_mut())
    else {
        return;
    };
    s.x.par_iter().for_each(|v| v.store(0, Relaxed));
    let Some(coarse) = coarser.first() else {
        for _ in 0..COARSEST_SWEEPS {
            for colour in [0, 1, 1, 0] {
                level.sweep(colour, &s.b, &s.x);
            }
        }
        return;
    };
    for _ in 0..SMOOTHING {
        level.sweep(0, &s.b, &s.x);
        level.sweep(1, &s.b, &s.x);
    }
    level.residual(&s.b, &s.x, &mut s.r);
    level.restrict(coarse, &s.r, &mut below[0].b);
    cycle(coarser, below);
    level.prolong_add(coarse, &below[0].x, &s.x);
    // The way up mirrors the way down, so the cycle is symmetric.
    for _ in 0..SMOOTHING {
        level.sweep(1, &s.b, &s.x);
        level.sweep(0, &s.b, &s.x);
    }
}
