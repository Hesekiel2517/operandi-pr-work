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
//! Outside the box the air stands still and holds nothing. The grids stay
//! dense, so checkpoints and the cache are as before; what is saved is
//! time, not memory. True sparse grids (tiles only where smoke is,
//! OpenVDB style) would also save the memory and suit thin, spread-out
//! smoke better.
//!
//! A domain whose `cfl` is 0 (fixed substeps) can move air any distance in
//! a step, so it always runs on the whole domain.

use crate::smoke_advect::Dims;
use crate::smoke_world::SmokeGrid;

/// Voxels of still air kept around the smoke on top of a step's reach.
/// Provisional: wide enough that the open box walls don't visibly pull
/// on a plume; the pressure solve sees the plume's surroundings.
pub(crate) const MARGIN: usize = 6;

/// A box of voxels: its near corner and size, in voxels of the domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub lo: [usize; 3],
    pub n: [usize; 3],
}

impl Window {
    pub fn whole(d: &Dims) -> Window {
        Window { lo: [0; 3], n: d.n }
    }

    pub fn is_whole(&self, d: &Dims) -> bool {
        *self == Window::whole(d)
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

    /// The face nodes across `axis` that the box holds, as a box of a
    /// field of `size` nodes.
    fn faces(&self, axis: usize) -> Window {
        let mut n = self.n;
        n[axis] += 1;
        Window { lo: self.lo, n }
    }

    pub fn holds(&self, ijk: [usize; 3]) -> bool {
        (0..3).all(|a| ijk[a] >= self.lo[a] && ijk[a] < self.lo[a] + self.n[a])
    }
}

/// Calls `row(full, part, len)` for each run of `len` nodes along x that
/// box `w` holds of a field of `size` nodes: where it starts in the whole
/// field and in the box's own copy.
fn rows(size: [usize; 3], w: &Window, mut row: impl FnMut(usize, usize, usize)) {
    let mut part = 0;
    for k in w.lo[2]..w.lo[2] + w.n[2] {
        for j in w.lo[1]..w.lo[1] + w.n[1] {
            row(w.lo[0] + size[0] * (j + size[1] * k), part, w.n[0]);
            part += w.n[0];
        }
    }
}

fn cut(size: [usize; 3], w: &Window, field: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(w.cells());
    rows(size, w, |full, _, len| {
        out.extend_from_slice(&field[full..full + len]);
    });
    out
}

fn paste(size: [usize; 3], w: &Window, part: &[f32], field: &mut [f32]) {
    rows(size, w, |full, at, len| {
        field[full..full + len].copy_from_slice(&part[at..at + len]);
    });
}

/// The box's part of the grid, as a grid of its own.
pub(crate) fn cut_grid(d: &Dims, w: &Window, grid: &SmokeGrid) -> SmokeGrid {
    let faces = |a: usize| (d.face_size(a), w.faces(a));
    let (su, wu) = faces(0);
    let (sv, wv) = faces(1);
    let (sw, ww) = faces(2);
    SmokeGrid {
        density: cut(d.n, w, &grid.density),
        temperature: cut(d.n, w, &grid.temperature),
        fuel: cut(d.n, w, &grid.fuel),
        flame: cut(d.n, w, &grid.flame),
        u: cut(su, &wu, &grid.u),
        v: cut(sv, &wv, &grid.v),
        w: cut(sw, &ww, &grid.w),
    }
}

/// Puts the box's grid back into the whole grid.
pub(crate) fn paste_grid(d: &Dims, w: &Window, part: &SmokeGrid, grid: &mut SmokeGrid) {
    paste(d.n, w, &part.density, &mut grid.density);
    paste(d.n, w, &part.temperature, &mut grid.temperature);
    paste(d.n, w, &part.fuel, &mut grid.fuel);
    paste(d.n, w, &part.flame, &mut grid.flame);
    paste(d.face_size(0), &w.faces(0), &part.u, &mut grid.u);
    paste(d.face_size(1), &w.faces(1), &part.v, &mut grid.v);
    paste(d.face_size(2), &w.faces(2), &part.w, &mut grid.w);
}

/// Stills the air the box `now` leaves out: every face in `before` (or,
/// when the box before isn't known, in the whole domain) that isn't in
/// `now`. Everything else outside a box is already empty and still.
pub(crate) fn still_outside(d: &Dims, before: Option<&Window>, now: &Window, grid: &mut SmokeGrid) {
    let whole = Window::whole(d);
    let before = before.unwrap_or(&whole);
    let fields = [&mut grid.u, &mut grid.v, &mut grid.w];
    for (axis, field) in fields.into_iter().enumerate() {
        let size = d.face_size(axis);
        let keep = now.faces(axis);
        let span = before.faces(axis);
        for k in span.lo[2]..span.lo[2] + span.n[2] {
            for j in span.lo[1]..span.lo[1] + span.n[1] {
                for i in span.lo[0]..span.lo[0] + span.n[0] {
                    if !keep.holds([i, j, k]) {
                        field[i + size[0] * (j + size[1] * k)] = 0.0;
                    }
                }
            }
        }
    }
}

/// The voxel ranges (`lo..hi`) holding anything, looked for inside `w`;
/// `None` when it is all empty.
pub(crate) fn busy_range(
    d: &Dims,
    w: &Window,
    grid: &SmokeGrid,
) -> Option<([usize; 3], [usize; 3])> {
    let mut lo = d.n;
    let mut hi = [0usize; 3];
    for k in w.lo[2]..w.lo[2] + w.n[2] {
        for j in w.lo[1]..w.lo[1] + w.n[1] {
            let row = d.cell(0, j, k);
            for i in w.lo[0]..w.lo[0] + w.n[0] {
                let c = row + i;
                let busy = grid.density[c] != 0.0
                    || grid.temperature[c] != 0.0
                    || grid.fuel[c] != 0.0
                    || grid.flame[c] != 0.0;
                if busy {
                    for (a, v) in [i, j, k].into_iter().enumerate() {
                        lo[a] = lo[a].min(v);
                        hi[a] = hi[a].max(v + 1);
                    }
                }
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
