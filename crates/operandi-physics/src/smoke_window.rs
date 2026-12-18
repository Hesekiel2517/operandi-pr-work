//! Working only where the smoke is (stage 9): each step runs on a box of
//! voxels around everything with smoke, heat, fuel or flame in it, and
//! around every source that is on, instead of on the whole domain.
//!
//! A big domain with a small plume in it then costs what the plume costs.
//! The box grows with the smoke: it keeps [`MARGIN`] voxels of air (plus
//! what a step can move, the CFL number) around it, so nothing reaches its
//! edge within one step, and it is worked out again every step. Where the
//! box ends inside the domain its walls are open: air may pass and the
//! pressure there is zero, as outside an open domain wall. Where it meets
//! a domain wall it takes that wall's setting.
//!
//! Outside the box the air stands still and holds nothing, so only the
//! box is kept: a domain's state ([`SmokeGrid`]) is the box's corner and
//! size and its grids, and memory too goes with the plume, not with the
//! domain. When the box moves, what the old and new boxes share is copied
//! over ([`resize`]). Within the box the grids are still dense; tiles only
//! where smoke is (OpenVDB style) would suit thin, spread-out smoke better.
//!
//! A domain whose `cfl` is 0 (fixed substeps) can move air any distance in
//! a step, so it always runs on the whole domain.

use crate::smoke_advect::Dims;
use serde::{Deserialize, Serialize};

use crate::smoke_world::SmokeGrid;

/// Voxels of still air kept around the smoke on top of a step's reach.
/// Provisional: wide enough that the open box walls don't visibly pull
/// on a plume; the pressure solve sees the plume's surroundings.
pub(crate) const MARGIN: usize = 6;

/// A box of voxels: its near corner and size, in voxels of the domain.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Window {
    pub lo: [usize; 3],
    pub n: [usize; 3],
}

impl Window {
    pub fn whole(d: &Dims) -> Window {
        Window { lo: [0; 3], n: d.n }
    }

    pub fn cells(&self) -> usize {
        self.n[0] * self.n[1] * self.n[2]
    }

    /// The grid of the box: its voxels, with the domain's voxel size.
    pub fn dims(&self, d: &Dims) -> Dims {
        Dims {
            n: self.n,
            dx: d.dx,
            origin: [0, 1, 2].map(|a| d.origin[a] + self.lo[a] as f32 * d.dx),
        }
    }

    /// The box's walls (−X, +X, −Y, +Y, −Z, +Z): closed only where it
    /// meets a closed domain wall.
    pub fn closed(&self, d: &Dims, domain: [bool; 6]) -> [bool; 6] {
        let mut closed = [false; 6];
        for a in 0..3 {
            closed[2 * a] = domain[2 * a] && self.lo[a] == 0;
            closed[2 * a + 1] = domain[2 * a + 1] && self.lo[a] + self.n[a] == d.n[a];
        }
        closed
    }

    /// The box around voxel ranges `lo..hi` (exclusive), grown by `grow`
    /// voxels each way and cut to the domain.
    pub fn around(d: &Dims, lo: [usize; 3], hi: [usize; 3], grow: usize) -> Window {
        let lo = lo.map(|v| v.saturating_sub(grow));
        let hi = [0, 1, 2].map(|a| (hi[a] + grow).min(d.n[a]));
        Window {
            lo,
            n: [0, 1, 2].map(|a| hi[a] - lo[a]),
        }
    }

    /// The domain's number for the box's voxel `c`.
    pub fn domain_cell(&self, d: &Dims, c: usize) -> usize {
        let at = self.dims(d).ijk(c);
        d.cell(at[0] + self.lo[0], at[1] + self.lo[1], at[2] + self.lo[2])
    }

    /// The box's number for the domain's voxel `c`, which it holds.
    pub fn box_cell(&self, d: &Dims, c: usize) -> usize {
        let at = d.ijk(c);
        self.dims(d)
            .cell(at[0] - self.lo[0], at[1] - self.lo[1], at[2] - self.lo[2])
    }

    /// The face nodes across `axis` that the box holds: one more along
    /// that axis.
    pub fn faces(&self, axis: usize) -> Window {
        let mut n = self.n;
        n[axis] += 1;
        Window { lo: self.lo, n }
    }
}

/// Copies the nodes two boxes of one field share. Each box is its first
/// node (in the domain's nodes) and its size in nodes.
fn copy_shared(
    from: &[f32],
    from_box: ([usize; 3], [usize; 3]),
    to: &mut [f32],
    to_box: ([usize; 3], [usize; 3]),
) {
    let (flo, fn_) = from_box;
    let (tlo, tn) = to_box;
    let lo = [0, 1, 2].map(|a| flo[a].max(tlo[a]));
    let hi = [0, 1, 2].map(|a| (flo[a] + fn_[a]).min(tlo[a] + tn[a]));
    if (0..3).any(|a| hi[a] <= lo[a]) {
        return;
    }
    let len = hi[0] - lo[0];
    for k in lo[2]..hi[2] {
        for j in lo[1]..hi[1] {
            let f = (lo[0] - flo[0]) + fn_[0] * ((j - flo[1]) + fn_[1] * (k - flo[2]));
            let t = (lo[0] - tlo[0]) + tn[0] * ((j - tlo[1]) + tn[1] * (k - tlo[2]));
            to[t..t + len].copy_from_slice(&from[f..f + len]);
        }
    }
}

/// The grid moved to box `to`: what the old box shares with it is kept,
/// the rest is empty, still air.
pub(crate) fn resize(grid: &SmokeGrid, to: Window) -> SmokeGrid {
    let from = grid.window();
    let mut out = SmokeGrid::empty(to);
    let cells = |w: &Window| (w.lo, w.n);
    for (src, dst) in [
        (&grid.density, &mut out.density),
        (&grid.temperature, &mut out.temperature),
        (&grid.fuel, &mut out.fuel),
        (&grid.flame, &mut out.flame),
    ] {
        copy_shared(src, cells(&from), dst, cells(&to));
    }
    for (axis, (src, dst)) in [
        (&grid.u, &mut out.u),
        (&grid.v, &mut out.v),
        (&grid.w, &mut out.w),
    ]
    .into_iter()
    .enumerate()
    {
        let (f, t) = (from.faces(axis), to.faces(axis));
        copy_shared(src, cells(&f), dst, cells(&t));
    }
    out
}

/// The voxel ranges (`lo..hi`, in the domain's voxels) holding anything
/// in the grid's box; `None` when it is all empty.
pub(crate) fn busy_range(grid: &SmokeGrid) -> Option<([usize; 3], [usize; 3])> {
    let w = grid.window();
    let mut lo = [usize::MAX; 3];
    let mut hi = [0usize; 3];
    let mut c = 0;
    for k in 0..w.n[2] {
        for j in 0..w.n[1] {
            for i in 0..w.n[0] {
                let busy = grid.density[c] != 0.0
                    || grid.temperature[c] != 0.0
                    || grid.fuel[c] != 0.0
                    || grid.flame[c] != 0.0;
                if busy {
                    for (a, v) in [i, j, k].into_iter().enumerate() {
                        lo[a] = lo[a].min(w.lo[a] + v);
                        hi[a] = hi[a].max(w.lo[a] + v + 1);
                    }
                }
                c += 1;
            }
        }
    }
    (0..3).all(|a| hi[a] > lo[a]).then_some((lo, hi))
}

/// Widens `lo..hi` to take in `other`.
pub(crate) fn union(
    a: Option<([usize; 3], [usize; 3])>,
    b: Option<([usize; 3], [usize; 3])>,
) -> Option<([usize; 3], [usize; 3])> {
    match (a, b) {
        (Some((alo, ahi)), Some((blo, bhi))) => Some((
            [0, 1, 2].map(|i| alo[i].min(blo[i])),
            [0, 1, 2].map(|i| ahi[i].max(bhi[i])),
        )),
        (x, None) | (None, x) => x,
    }
}
