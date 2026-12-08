// The optimal partition below is ported from PolyPartition
// (https://github.com/ivanfratric/polypartition, b000a4a,
// `TPPLPartition::ConvexPartition_OPT`, `TypeA`, `TypeB`, `UpdateState`):
//
//   MIT License
//
//   Copyright (c) 2011-2021 Ivan Fratric and contributors.
//
//   Permission is hereby granted, free of charge, to any person obtaining
//   a copy of this software and associated documentation files (the
//   "Software"), to deal in the Software without restriction, including
//   without limitation the rights to use, copy, modify, merge, publish,
//   distribute, sublicense, and/or sell copies of the Software, and to
//   permit persons to whom the Software is furnished to do so, subject to
//   the following conditions:
//
//   The above copyright notice and this permission notice shall be
//   included in all copies or substantial portions of the Software.
//
//   THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
//   EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
//   MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
//   IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
//   CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
//   TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
//   SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
//
// Changes for Operandi: Rust, a visibility test with a length tolerance
// and forbidden diagonals (ones that already exist as mesh edges), and a
// check of the result with a Hertel-Mehlhorn fallback.
//! Convex Partitioning for Triangulate (`poly.cdt type:convexPartitioning`,
//! after Taz's triangulate kit, which calls CGAL's
//! `optimal_convex_partition_2`): split a simple polygon into as few convex
//! polygons as possible, using only its own corners (no new points).
//!
//! The optimal partition is the dynamic programme of J. M. Keil and J.
//! Snoeyink, "On the time bound for convex decomposition of simple
//! polygons", IJCGA 12(3), 2002 (O(n³) time and memory here). Its result is
//! checked (every piece convex, the pieces' area adds up, no forbidden
//! diagonal); if the check fails, or the polygon has more corners than
//! [`MAX_OPTIMAL_CORNERS`], the Hertel-Mehlhorn method is used instead
//! (S. Hertel, K. Mehlhorn, 1983: triangulate, then drop every diagonal
//! that leaves both sides convex; at most four times the optimum).
use glam::DVec2;
use std::collections::{BTreeMap, VecDeque};

/// Above this many corners the O(n³) table is too big; Hertel-Mehlhorn
/// takes over. 512³ pairs of small lists stay well under a gigabyte only
/// because most pair lists are empty; a modelling n-gon rarely has more.
pub const MAX_OPTIMAL_CORNERS: usize = 512;

/// Twice the signed area of `abc` (positive for a left turn).
fn cross(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

/// PolyPartition's `IsConvex`: a strict left turn.
fn left(a: DVec2, b: DVec2, c: DVec2) -> bool {
    cross(a, b, c) > 0.
}

/// PolyPartition's `IsReflex`: a strict right turn.
fn reflex(a: DVec2, b: DVec2, c: DVec2) -> bool {
    cross(a, b, c) < 0.
}

/// Is `p` inside the cone at corner `b` between `a` (before) and `c`
/// (after)? PolyPartition's `InCone`.
fn in_cone(a: DVec2, b: DVec2, c: DVec2, p: DVec2) -> bool {
    if left(a, b, c) {
        left(a, b, p) && left(b, c, p)
    } else {
        left(a, b, p) || left(b, c, p)
    }
}

fn point_segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 <= 0. {
        return p.distance(a);
    }
    let t = ((p - a).dot(d) / len2).clamp(0., 1.);
    (a + d * t).distance(p)
}

fn segments_close(a: DVec2, b: DVec2, c: DVec2, d: DVec2, eps: f64) -> bool {
    let (o1, o2) = (cross(a, b, c), cross(a, b, d));
    let (o3, o4) = (cross(c, d, a), cross(c, d, b));
    if o1 * o2 < 0. && o3 * o4 < 0. {
        return true;
    }
    point_segment_distance(a, c, d) <= eps
        || point_segment_distance(b, c, d) <= eps
        || point_segment_distance(c, a, b) <= eps
        || point_segment_distance(d, a, b) <= eps
}

/// Can corners `i` and `j` (not neighbours) be joined by a diagonal inside
/// the polygon that stays clear of every other edge?
fn diagonal_ok(q: &[DVec2], i: usize, j: usize, eps: f64) -> bool {
    let n = q.len();
    let (pi, pj) = (q[i], q[j]);
    if !in_cone(q[(i + n - 1) % n], pi, q[(i + 1) % n], pj)
        || !in_cone(q[(j + n - 1) % n], pj, q[(j + 1) % n], pi)
    {
        return false;
    }
    (0..n).all(|k| {
        let l = (k + 1) % n;
        if k == i || k == j || l == i || l == j {
            return true;
        }
        !segments_close(pi, pj, q[k], q[l], eps)
    })
}

#[derive(Clone, Default)]
struct State {
    visible: bool,
    weight: i64,
    /// Narrowest pairs, front first (PolyPartition's `pairs`).
    pairs: VecDeque<(usize, usize)>,
}

/// Accumulated floating-point error allowed when checking the pieces against their source.
const PARTITION_AREA_TOLERANCE: f64 = 1e-9;

const UNREACHED: i64 = i32::MAX as i64;

struct Table {
    n: usize,
    states: Vec<State>,
    convex: Vec<bool>,
}

impl Table {
    fn at(&self, i: usize, j: usize) -> &State {
        &self.states[i * self.n + j]
    }
    fn at_mut(&mut self, i: usize, j: usize) -> &mut State {
        &mut self.states[i * self.n + j]
    }

    fn update(&mut self, a: usize, b: usize, w: i64, i: usize, j: usize) {
        let state = self.at_mut(a, b);
        if w > state.weight {
            return;
        }
        if w < state.weight {
            state.pairs.clear();
            state.pairs.push_front((i, j));
            state.weight = w;
        } else {
            if state.pairs.front().is_some_and(|f| i <= f.0) {
                return;
            }
            while state.pairs.front().is_some_and(|f| f.1 >= j) {
                state.pairs.pop_front();
            }
            state.pairs.push_front((i, j));
        }
    }

    fn type_a(&mut self, q: &[DVec2], i: usize, j: usize, k: usize) {
        if !self.at(i, j).visible {
            return;
        }
        let mut top = j;
        let mut w = self.at(i, j).weight;
        if k - j > 1 {
            if !self.at(j, k).visible {
                return;
            }
            w += self.at(j, k).weight + 1;
        }
        if j - i > 1 {
            let pairs = &self.at(i, j).pairs;
            let mut last = None;
            for idx in (0..pairs.len()).rev() {
                if !reflex(q[pairs[idx].1], q[j], q[k]) {
                    last = Some(idx);
                } else {
                    break;
                }
            }
            match last {
                None => w += 1,
                Some(idx) => {
                    if reflex(q[k], q[i], q[pairs[idx].0]) {
                        w += 1;
                    } else {
                        top = pairs[idx].0;
                    }
                }
            }
        }
        self.update(i, k, w, top, j);
    }

    fn type_b(&mut self, q: &[DVec2], i: usize, j: usize, k: usize) {
        if !self.at(j, k).visible {
            return;
        }
        let mut top = j;
        let mut w = self.at(j, k).weight;
        if j - i > 1 {
            if !self.at(i, j).visible {
                return;
            }
            w += self.at(i, j).weight + 1;
        }
        if k - j > 1 {
            let pairs = &self.at(j, k).pairs;
            if !pairs.is_empty() && !reflex(q[i], q[j], q[pairs[0].0]) {
                let mut last = 0;
                let mut idx = 0;
                while idx < pairs.len() && !reflex(q[i], q[j], q[pairs[idx].0]) {
                    last = idx;
                    idx += 1;
                }
                if reflex(q[pairs[last].1], q[k], q[i]) {
                    w += 1;
                } else {
                    top = pairs[last].1;
                }
            } else {
                w += 1;
            }
        }
        self.update(i, k, w, j, top);
    }
}

/// Keil-Snoeyink's optimal partition of the counter-clockwise simple
/// polygon `q`. `None` when it finds none (a forbidden diagonal can leave
/// no way through).
fn optimal(
    q: &[DVec2],
    eps: f64,
    forbidden: &dyn Fn(usize, usize) -> bool,
) -> Option<Vec<Vec<usize>>> {
    let n = q.len();
    let mut table = Table {
        n,
        states: vec![State::default(); n * n],
        convex: vec![false; n],
    };
    for i in 1..n {
        table.convex[i] = !reflex(q[i - 1], q[i], q[(i + 1) % n]);
    }
    for i in 0..n - 1 {
        for j in i + 1..n {
            let neighbours = j == i + 1;
            let visible = neighbours || (!forbidden(i, j) && diagonal_ok(q, i, j, eps));
            let s = table.at_mut(i, j);
            s.visible = visible;
            s.weight = if neighbours { 0 } else { UNREACHED };
        }
    }
    for i in 0..n.saturating_sub(2) {
        let j = i + 2;
        if table.at(i, j).visible {
            let s = table.at_mut(i, j);
            s.weight = 0;
            s.pairs.push_back((i + 1, i + 1));
        }
    }
    table.at_mut(0, n - 1).visible = true;
    // By PolyPartition's convention.
    table.convex[0] = false;
    for gap in 3..n {
        for i in 0..n - gap {
            if table.convex[i] {
                continue;
            }
            let k = i + gap;
            if table.at(i, k).visible {
                if !table.convex[k] {
                    for j in i + 1..k {
                        table.type_a(q, i, j, k);
                    }
                } else {
                    for j in i + 1..k - 1 {
                        if table.convex[j] {
                            continue;
                        }
                        table.type_a(q, i, j, k);
                    }
                    table.type_a(q, i, k - 1, k);
                }
            }
        }
        for k in gap..n {
            if table.convex[k] {
                continue;
            }
            let i = k - gap;
            if table.convex[i] && table.at(i, k).visible {
                table.type_b(q, i, i + 1, k);
                for j in i + 2..k {
                    if table.convex[j] {
                        continue;
                    }
                    table.type_b(q, i, j, k);
                }
            }
        }
    }
    prune(&mut table)?;
    Some(collect(&table))
}

/// PolyPartition's first recovery pass: trims the pair lists so that the
/// second pass reads one consistent solution.
fn prune(table: &mut Table) -> Option<()> {
    let n = table.n;
    let mut stack: Vec<(usize, usize)> = vec![(0, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b - a <= 1 {
            continue;
        }
        let pairs = &table.at(a, b).pairs;
        if pairs.is_empty() {
            return None;
        }
        if !table.convex[a] {
            let last = *pairs.back()?;
            let j = last.1;
            stack.push((j, b));
            if j - a > 1 {
                if last.0 != last.1 {
                    let inner = &mut table.at_mut(a, j).pairs;
                    loop {
                        let back = *inner.back()?;
                        if last.0 != back.0 {
                            inner.pop_back();
                        } else {
                            break;
                        }
                    }
                }
                stack.push((a, j));
            }
        } else {
            let first = *pairs.front()?;
            let j = first.0;
            stack.push((a, j));
            if b - j > 1 {
                if first.0 != first.1 {
                    let inner = &mut table.at_mut(j, b).pairs;
                    loop {
                        let front = *inner.front()?;
                        if first.1 != front.1 {
                            inner.pop_front();
                        } else {
                            break;
                        }
                    }
                }
                stack.push((j, b));
            }
        }
    }
    Some(())
}

/// PolyPartition's second recovery pass: the pieces, each as ascending
/// corner numbers (so counter-clockwise, like the polygon).
fn collect(table: &Table) -> Vec<Vec<usize>> {
    let n = table.n;
    let mut pieces = Vec::new();
    let mut diagonals: VecDeque<(usize, usize)> = VecDeque::from([(0, n - 1)]);
    while let Some(diagonal) = diagonals.pop_front() {
        if diagonal.1 - diagonal.0 <= 1 {
            continue;
        }
        let mut indices = vec![diagonal.0, diagonal.1];
        let mut inner: VecDeque<(usize, usize)> = VecDeque::from([diagonal]);
        while let Some((a, b)) = inner.pop_front() {
            if b - a <= 1 {
                continue;
            }
            let pairs = &table.at(a, b).pairs;
            let (j, ij_real, jk_real) = if !table.convex[a] {
                let last = pairs.back().copied().unwrap_or((a + 1, a + 1));
                (last.1, last.0 == last.1, true)
            } else {
                let first = pairs.front().copied().unwrap_or((a + 1, a + 1));
                (first.0, true, first.0 == first.1)
            };
            if ij_real {
                diagonals.push_back((a, j));
            } else {
                inner.push_back((a, j));
            }
            if jk_real {
                diagonals.push_back((j, b));
            } else {
                inner.push_back((j, b));
            }
            indices.push(j);
        }
        indices.sort_unstable();
        indices.dedup();
        pieces.push(indices);
    }
    pieces
}

/// Is the counter-clockwise loop `piece` convex (no right turn beyond the
/// area tolerance)?
pub(crate) fn is_convex(q: &[DVec2], piece: &[usize], min_area2: f64) -> bool {
    let m = piece.len();
    m >= 3
        && (0..m).all(|k| {
            let (a, b, c) = (q[piece[k]], q[piece[(k + 1) % m]], q[piece[(k + 2) % m]]);
            cross(a, b, c) >= -min_area2
        })
}

fn area2(q: &[DVec2], piece: &[usize]) -> f64 {
    let m = piece.len();
    (0..m)
        .map(|k| q[piece[k]].perp_dot(q[piece[(k + 1) % m]]))
        .sum()
}

/// Every piece convex with positive area, the areas adding up to the
/// polygon's, every corner used, and no forbidden diagonal.
fn check(
    q: &[DVec2],
    pieces: &[Vec<usize>],
    min_area2: f64,
    forbidden: &dyn Fn(usize, usize) -> bool,
) -> bool {
    let n = q.len();
    let whole: Vec<usize> = (0..n).collect();
    let total = area2(q, &whole);
    let mut sum = 0.;
    let mut used = vec![false; n];
    for p in pieces {
        if !is_convex(q, p, min_area2) || area2(q, p) <= min_area2 {
            return false;
        }
        sum += area2(q, p);
        for k in 0..p.len() {
            let (a, b) = (p[k], p[(k + 1) % p.len()]);
            used[a] = true;
            let boundary = b == (a + 1) % n || a == (b + 1) % n;
            if !boundary && forbidden(a.min(b), a.max(b)) {
                return false;
            }
        }
    }
    used.iter().all(|&u| u)
        && (sum - total).abs() <= PARTITION_AREA_TOLERANCE * total.abs().max(min_area2)
}

/// Hertel-Mehlhorn: start from `triangles` (counter-clockwise corner
/// triples) and drop each diagonal whose two sides merge into a convex
/// polygon.
pub(crate) fn hertel_mehlhorn(
    q: &[DVec2],
    triangles: &[[usize; 3]],
    min_area2: f64,
) -> Vec<Vec<usize>> {
    let n = q.len();
    let mut pieces: Vec<Option<Vec<usize>>> = triangles.iter().map(|t| Some(t.to_vec())).collect();
    // Which piece holds each directed inner edge.
    let mut owner: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (p, t) in triangles.iter().enumerate() {
        for k in 0..3 {
            owner.insert((t[k], t[(k + 1) % 3]), p);
        }
    }
    let diagonals: Vec<(usize, usize)> = owner
        .keys()
        .copied()
        .filter(|&(a, b)| a < b && b != a + 1 && !(a == 0 && b == n - 1))
        .collect();
    for (a, b) in diagonals {
        let (Some(&pa), Some(&pb)) = (owner.get(&(a, b)), owner.get(&(b, a))) else {
            continue;
        };
        if pa == pb {
            continue;
        }
        let (Some(x), Some(y)) = (pieces[pa].as_ref(), pieces[pb].as_ref()) else {
            continue;
        };
        // `x` runs a → b, `y` runs b → a: x from b round to a, then y's
        // corners strictly between a and b.
        let start_x = x.iter().position(|&v| v == b).unwrap_or(0);
        let start_y = y.iter().position(|&v| v == a).unwrap_or(0);
        let mut merged: Vec<usize> = (0..x.len()).map(|k| x[(start_x + k) % x.len()]).collect();
        merged.extend((1..y.len() - 1).map(|k| y[(start_y + k) % y.len()]));
        if !is_convex(q, &merged, min_area2) {
            continue;
        }
        for k in 0..merged.len() {
            owner.insert((merged[k], merged[(k + 1) % merged.len()]), pa);
        }
        owner.remove(&(a, b));
        owner.remove(&(b, a));
        pieces[pa] = Some(merged);
        pieces[pb] = None;
    }
    pieces.into_iter().flatten().collect()
}

/// Convex pieces of the counter-clockwise simple polygon `q` (corner
/// numbers, counter-clockwise), as few as the optimal partition finds;
/// `triangles` is a triangulation of `q` for the fallback. `forbidden(i,
/// j)` (`i < j`) names diagonals that must not be used.
pub fn convex_partition(
    q: &[DVec2],
    triangles: &[[usize; 3]],
    eps: f64,
    min_area2: f64,
    forbidden: &dyn Fn(usize, usize) -> bool,
) -> Vec<Vec<usize>> {
    let n = q.len();
    if n <= 3 {
        return vec![(0..n).collect()];
    }
    if n <= MAX_OPTIMAL_CORNERS
        && let Some(pieces) = optimal(q, eps, forbidden)
        && check(q, &pieces, min_area2, forbidden)
    {
        return pieces;
    }
    hertel_mehlhorn(q, triangles, min_area2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ear_triangles(n: usize) -> Vec<[usize; 3]> {
        (1..n - 1).map(|k| [0, k, k + 1]).collect()
    }

    #[test]
    fn a_convex_polygon_stays_whole() {
        let q: Vec<DVec2> = (0..6)
            .map(|k| {
                let a = k as f64 * std::f64::consts::TAU / 6.;
                DVec2::new(a.cos(), a.sin())
            })
            .collect();
        let pieces = convex_partition(&q, &ear_triangles(6), 1e-9, 1e-12, &|_, _| false);
        assert_eq!(pieces, vec![(0..6).collect::<Vec<_>>()]);
    }

    #[test]
    fn an_l_shape_takes_two_pieces() {
        let q = [
            DVec2::new(0., 0.),
            DVec2::new(2., 0.),
            DVec2::new(2., 1.),
            DVec2::new(1., 1.),
            DVec2::new(1., 2.),
            DVec2::new(0., 2.),
        ];
        let pieces = convex_partition(&q, &[], 1e-9, 1e-12, &|_, _| false);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert!(check(&q, &pieces, 1e-12, &|_, _| false));
    }

    #[test]
    fn a_comb_takes_the_fewest_pieces() {
        // A comb with three teeth has four reflex corners; only the two on
        // either side of the middle tooth share a diagonal, so the fewest
        // is four pieces.
        let q = [
            DVec2::new(0., 0.),
            DVec2::new(5., 0.),
            DVec2::new(5., 2.),
            DVec2::new(4., 2.),
            DVec2::new(4., 1.),
            DVec2::new(3., 1.),
            DVec2::new(3., 2.),
            DVec2::new(2., 2.),
            DVec2::new(2., 1.),
            DVec2::new(1., 1.),
            DVec2::new(1., 2.),
            DVec2::new(0., 2.),
        ];
        let pieces = convex_partition(&q, &[], 1e-9, 1e-12, &|_, _| false);
        assert!(check(&q, &pieces, 1e-12, &|_, _| false), "{pieces:?}");
        assert_eq!(pieces.len(), 4, "{pieces:?}");
    }

    #[test]
    fn hertel_mehlhorn_merges_a_fan_back_into_convex_pieces() {
        let q = [
            DVec2::new(0., 0.),
            DVec2::new(2., 0.),
            DVec2::new(2., 1.),
            DVec2::new(1., 1.),
            DVec2::new(1., 2.),
            DVec2::new(0., 2.),
        ];
        // Fan from the reflex corner 3.
        let tris = [[3, 4, 5], [3, 5, 0], [3, 0, 1], [3, 1, 2]];
        let pieces = hertel_mehlhorn(&q, &tris, 1e-12);
        assert!(pieces.len() <= 3 && pieces.len() >= 2, "{pieces:?}");
        assert!(check(&q, &pieces, 1e-12, &|_, _| false), "{pieces:?}");
    }
}
