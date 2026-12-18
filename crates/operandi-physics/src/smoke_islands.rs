//! Separate smoke in separate boxes (stage 9). One box around all of a
//! domain's smoke (`smoke_window.rs`) is mostly still air when two plumes
//! stand at opposite ends of the domain. So the domain's busy voxels are
//! gathered in tiles of [`TILE`]³, tiles whose boxes would meet are put
//! together, and each group (an island) gets a box and grids of its own.
//! Each box is then stepped on its own, so the cost goes with the smoke
//! and not with the air between.
//!
//! Boxes never overlap or touch, so every voxel and face belongs to one
//! box at most. Islands that come near each other become one before their
//! margins meet, and one that breaks apart becomes two; what the old boxes
//! held is copied over. Between boxes the air stands still and the
//! pressure is zero, as at any box edge inside the domain: plumes further
//! apart than two margins don't feel each other.
//!
//! The result depends only on the smoke, never on threads: tiles are read
//! in voxel order and the boxes are ordered by their near corner.
//!
//! The liquid uses the same boxes (`flip_islands.rs`).

use crate::smoke_advect::Dims;
use crate::smoke_window::{Window, copy_grid};
use crate::smoke_world::SmokeGrid;

/// Voxels along a tile's side.
const TILE: usize = 8;

/// Voxel ranges `lo..hi` (exclusive), in the domain's voxels.
type Range = ([usize; 3], [usize; 3]);

/// The busy voxels of a domain, gathered in tiles: each tile keeps the
/// tight range of what is in it.
pub(crate) struct Busy {
    /// Tiles along x, y and z.
    n: [usize; 3],
    tiles: Vec<Option<Range>>,
}

impl Busy {
    /// Nothing marked yet in domain `d`.
    pub fn new(d: &Dims) -> Busy {
        let n = d.n.map(|v| v.div_ceil(TILE));
        Busy {
            n,
            tiles: vec![None; n[0] * n[1] * n[2]],
        }
    }

    /// Marks the domain's voxel `at`.
    pub fn add(&mut self, at: [usize; 3]) {
        let one = (at, at.map(|v| v + 1));
        let [i, j, k] = at.map(|v| v / TILE);
        let tile = &mut self.tiles[i + self.n[0] * (j + self.n[1] * k)];
        *tile = Some(tile.map_or(one, |r| join(r, one)));
    }

    /// Marks every voxel of a box's grid with anything in it.
    pub fn add_grid(&mut self, grid: &SmokeGrid) {
        let w = grid.window;
        for c in 0..w.cells() {
            if grid.busy(c) {
                let at = [c % w.n[0], (c / w.n[0]) % w.n[1], c / (w.n[0] * w.n[1])];
                self.add([0, 1, 2].map(|a| at[a] + w.lo[a]));
            }
        }
    }

    /// The range around everything marked; `None` when nothing is.
    pub fn range(&self) -> Option<Range> {
        self.tiles.iter().flatten().copied().reduce(join)
    }

    /// One box per island, grown by `grow` voxels each way and cut to the
    /// domain. No two overlap or touch.
    pub fn windows(&self, d: &Dims, grow: usize) -> Vec<Window> {
        let mut islands: Vec<(Range, Window)> = Vec::new();
        for &tile in self.tiles.iter().flatten() {
            add_island(&mut islands, d, tile, grow);
        }
        let mut windows: Vec<Window> = islands.into_iter().map(|i| i.1).collect();
        windows.sort_by_key(|w| [w.lo[2], w.lo[1], w.lo[0]]);
        windows
    }
}

/// Puts `range` among the islands, taking in every island its box meets
/// (and those the larger box then meets).
fn add_island(islands: &mut Vec<(Range, Window)>, d: &Dims, mut range: Range, grow: usize) {
    loop {
        let window = Window::around(d, range.0, range.1, grow);
        let Some(met) = islands.iter().position(|(_, w)| meet(w, &window)) else {
            islands.push((range, window));
            return;
        };
        range = join(range, islands.swap_remove(met).0);
    }
}

fn join(a: Range, b: Range) -> Range {
    (
        [0, 1, 2].map(|i| a.0[i].min(b.0[i])),
        [0, 1, 2].map(|i| a.1[i].max(b.1[i])),
    )
}

/// Whether two boxes overlap or touch (touching boxes share faces).
fn meet(a: &Window, b: &Window) -> bool {
    (0..3).all(|i| a.lo[i] <= b.lo[i] + b.n[i] && b.lo[i] <= a.lo[i] + a.n[i])
}

/// Moves a domain's grids to the boxes `to`: what old and new boxes share
/// is kept, the rest is empty, still air.
pub(crate) fn rebox(grids: &mut Vec<SmokeGrid>, to: &[Window]) {
    if grids.iter().map(|g| g.window).eq(to.iter().copied()) {
        return;
    }
    let mut old = std::mem::take(grids);
    for &window in to {
        if let Some(same) = old.iter().position(|g| g.window == window) {
            // Boxes never overlap, so no other new box needs this one.
            grids.push(old.swap_remove(same));
            continue;
        }
        let mut grid = SmokeGrid::empty(window);
        for from in &old {
            copy_grid(from, &mut grid);
        }
        grids.push(grid);
    }
}
