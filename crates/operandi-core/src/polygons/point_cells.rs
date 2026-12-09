//! Points sorted into a grid of cubes, so a tool that asks "which points
//! are near this one" or "which points lie along this edge" looks at the
//! neighbourhood, not at every point of the mesh. Comparing every point
//! with every other (or with every edge) made whole-mesh Merge and Mesh
//! Cleanup's Fix Gaps quadratic (meshop_scaling_guard, 2026-12-09).

use glam::DVec3;
use std::collections::HashMap;

pub(crate) struct PointCells {
    low: DVec3,
    size: f64,
    /// The points (by their place in the list given) in each cell, rising.
    cells: HashMap<[i64; 3], Vec<usize>>,
    cell_of: Vec<[i64; 3]>,
}

impl PointCells {
    /// The grid's finest division of the points' longest side: a tiny or
    /// zero reach must not make more cells than there is point in.
    const MOST_CELLS_A_SIDE: f64 = 1024.;
    /// Cells are a shade wider than the reach asked for, so rounding in
    /// the division can't put two points just in reach two cells apart.
    const CELL_MARGIN: f64 = 1. + 1e-9;

    /// A grid whose cells are at least `reach` wide: two points within
    /// `reach` of each other are in the same cell or in touching cells.
    /// None when the points or the reach are not finite, or all points
    /// coincide and the reach is zero; the caller then looks at everything,
    /// as it did before the grid.
    pub(crate) fn new(points: impl Iterator<Item = DVec3> + Clone, reach: f64) -> Option<Self> {
        let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let mut count = 0usize;
        for p in points.clone() {
            if !p.is_finite() {
                return None;
            }
            (low, high) = (low.min(p), high.max(p));
            count += 1;
        }
        if count == 0 || !reach.is_finite() {
            return None;
        }
        let longest = (high - low).max_element();
        // About one point per cell along the longest side, when the reach
        // allows cells that small.
        let a_side = (count as f64).sqrt().clamp(1., Self::MOST_CELLS_A_SIDE);
        let size = (reach * Self::CELL_MARGIN).max(longest / a_side);
        if !size.is_finite() || size <= 0. {
            return None;
        }
        let mut grid = Self {
            low,
            size,
            cells: HashMap::new(),
            cell_of: Vec::with_capacity(count),
        };
        for (i, p) in points.enumerate() {
            let cell = grid.cell(p);
            grid.cells.entry(cell).or_default().push(i);
            grid.cell_of.push(cell);
        }
        Some(grid)
    }

    fn cell(&self, p: DVec3) -> [i64; 3] {
        ((p - self.low) / self.size)
            .floor()
            .to_array()
            .map(|x| x as i64)
    }

    /// Calls `pair(i, j)` with `i < j` for every two points in the same
    /// cell or in touching cells, `i` rising.
    pub(crate) fn near_pairs(&self, pair: &mut impl FnMut(usize, usize)) {
        for (i, &[x, y, z]) in self.cell_of.iter().enumerate() {
            let touching = (-1..=1).flat_map(|dx| {
                (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| [x + dx, y + dy, z + dz]))
            });
            for cell in touching {
                let Some(others) = self.cells.get(&cell) else {
                    continue;
                };
                let after = others.partition_point(|&j| j <= i);
                others[after..].iter().for_each(|&j| pair(i, j));
            }
        }
    }

    /// The points that may lie in the box from `low` to `high` (every
    /// point that does, and some neighbours), rising, into `found`.
    /// Returns false, leaving `found` empty, when the box spans more cells
    /// than `most_cells`: the caller then looks at every point.
    pub(crate) fn in_box(
        &self,
        low: DVec3,
        high: DVec3,
        most_cells: usize,
        found: &mut Vec<usize>,
    ) -> bool {
        found.clear();
        // One cell wider all round: rounding near a cell wall can't hide a
        // point.
        let (from, to) = (
            self.cell(low).map(|c| c - 1),
            self.cell(high).map(|c| c + 1),
        );
        let span = |axis: usize| usize::try_from(to[axis] - from[axis] + 1).unwrap_or(usize::MAX);
        let cells = span(0).saturating_mul(span(1)).saturating_mul(span(2));
        if cells > most_cells {
            return false;
        }
        for x in from[0]..=to[0] {
            for y in from[1]..=to[1] {
                for z in from[2]..=to[2] {
                    if let Some(points) = self.cells.get(&[x, y, z]) {
                        found.extend_from_slice(points);
                    }
                }
            }
        }
        found.sort_unstable();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scattered(count: usize) -> Vec<DVec3> {
        // A fixed pseudo-random scatter (no dependency on a random crate).
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 10_000) as f64 / 1_000.
        };
        (0..count)
            .map(|_| DVec3::new(next(), next(), next() * 0.1))
            .collect()
    }

    #[test]
    fn near_pairs_miss_no_pair_within_reach() {
        let points = scattered(400);
        for reach in [0., 0.05, 0.4, 3.] {
            let grid = PointCells::new(points.iter().copied(), reach).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            grid.near_pairs(&mut |i, j| {
                assert!(i < j);
                assert!(seen.insert((i, j)), "a pair came twice");
            });
            for i in 0..points.len() {
                for j in i + 1..points.len() {
                    if points[i].distance(points[j]) <= reach {
                        assert!(seen.contains(&(i, j)), "missed {i},{j} at reach {reach}");
                    }
                }
            }
        }
    }

    #[test]
    fn in_box_misses_no_point_inside() {
        let points = scattered(400);
        let grid = PointCells::new(points.iter().copied(), 0.).unwrap();
        let mut found = Vec::new();
        for (low, high) in [
            (DVec3::splat(2.), DVec3::splat(4.)),
            (DVec3::new(0., 0., 0.), DVec3::new(10., 0.3, 1.)),
            (DVec3::new(5., 5., 0.5), DVec3::new(5., 5., 0.5)),
        ] {
            assert!(grid.in_box(low, high, usize::MAX, &mut found));
            assert!(found.windows(2).all(|w| w[0] < w[1]));
            for (i, p) in points.iter().enumerate() {
                if p.cmpge(low).all() && p.cmple(high).all() {
                    assert!(found.contains(&i));
                }
            }
        }
        assert!(!grid.in_box(DVec3::ZERO, DVec3::splat(10.), 1, &mut found));
        assert!(found.is_empty());
    }

    #[test]
    fn odd_input_gets_no_grid() {
        assert!(PointCells::new([DVec3::NAN].into_iter(), 1.).is_none());
        assert!(PointCells::new([DVec3::ONE].into_iter(), f64::INFINITY).is_none());
        assert!(PointCells::new([DVec3::ONE, DVec3::ONE].into_iter(), 0.).is_none());
        assert!(PointCells::new(std::iter::empty(), 1.).is_none());
    }
}
