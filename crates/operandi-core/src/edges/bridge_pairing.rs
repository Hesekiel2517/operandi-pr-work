//! Which point of one Bridge end joins which point of the other
//! (bridge-parity-2026-12-02 BR2-03/BR2-04). Both polygon and edge Bridge
//! use it. A bridge is a list of columns, each joining one point of end A
//! to one point of end B; with uneven counts there is a column per point
//! of the larger end, and neighbouring columns can share a point of the
//! smaller end (that row's polygon is then a triangle).
use glam::DVec3;

/// Two pairings whose total distances differ by less than this fraction
/// count as equally good (a square turned 45° against another, BRP-rot45).
const TIE: f64 = 1e-9;

/// Most candidate pairings tried for uneven closed loops (start point of
/// the larger loop × start point of the smaller × points); past it only the
/// larger loop's first point is tried as a start.
const UNEVEN_SEARCH_BUDGET: usize = 4_000_000;

/// One column: an index into the A points and one into the B points.
pub(crate) type Column = (usize, usize);

/// A pairing and its total distance.
pub(crate) struct Pairing {
    pub cost: f64,
    pub columns: Vec<Column>,
}

fn cost(pos: &dyn Fn(u32) -> DVec3, a: &[u32], b: &[u32], columns: &[Column]) -> f64 {
    columns
        .iter()
        .map(|&(i, j)| pos(a[i]).distance(pos(b[j])))
        .sum()
}

/// `x` is no worse than `best` (ties go to the later candidate: the
/// reference pairs "one point over" on a tie, BRP-rot45 and BRP-orient).
fn no_worse(x: f64, best: f64) -> bool {
    x <= best + best.abs().max(1.) * TIE
}

/// Pair two ends with the same number of points, both already in their
/// bridge directions. Open ends pair first to first. Closed ends try every
/// starting point of B and keep the least total distance; `twist` then
/// moves B's start on by that many points (BR07, BRP-twist-1).
pub(crate) fn equal(
    pos: &dyn Fn(u32) -> DVec3,
    a: &[u32],
    b: &[u32],
    closed: bool,
    twist: i32,
) -> Pairing {
    let n = a.len();
    let shifted = |phase: usize| -> Vec<Column> { (0..n).map(|i| (i, (i + phase) % n)).collect() };
    if !closed {
        let columns = shifted(0);
        return Pairing {
            cost: cost(pos, a, b, &columns),
            columns,
        };
    }
    let mut best = (f64::INFINITY, 0);
    for phase in 0..n {
        let c = cost(pos, a, b, &shifted(phase));
        if no_worse(c, best.0) {
            best = (c, phase);
        }
    }
    let phase = (best.1 as i64 + twist as i64).rem_euclid(n as i64) as usize;
    let columns = shifted(phase);
    Pairing {
        cost: cost(pos, a, b, &columns),
        columns,
    }
}

/// Pair two ends with different point counts (BR2-03). One column per point
/// of the larger end, in its order; each joins a point of the smaller end,
/// stepping on by at most one point per column, so the smaller end's points
/// fan out. With one segment each larger point takes its nearest smaller
/// point, as measured (BRP-uneven-4-6-s1, BRP-e-2v3); with more segments,
/// or when nearest points don't run once round in order, the smaller end's
/// points are shared out evenly (BRP-e-2v3-s2). Returns `None` when no
/// in-order pairing exists.
pub(crate) fn uneven(
    pos: &dyn Fn(u32) -> DVec3,
    a: &[u32],
    b: &[u32],
    closed: bool,
    segments: u32,
    twist: i32,
) -> Option<Pairing> {
    let a_is_big = a.len() > b.len();
    let (big, small) = if a_is_big { (a, b) } else { (b, a) };
    let nearest = (segments <= 1)
        .then(|| nearest_partners(pos, big, small, closed))
        .flatten();
    let mut partner = match nearest {
        Some(p) => p,
        None => even_partners(pos, big, small, closed)?,
    };
    if closed && twist != 0 {
        let m = small.len() as i64;
        for p in &mut partner {
            *p = (*p as i64 + twist as i64).rem_euclid(m) as usize;
        }
    }
    let columns: Vec<Column> = partner
        .iter()
        .enumerate()
        .map(|(k, &p)| if a_is_big { (k, p) } else { (p, k) })
        .collect();
    Some(Pairing {
        cost: cost(pos, a, b, &columns),
        columns,
    })
}

/// Each `big` point's nearest `small` point, if those run in order: once
/// round a closed end, or first to last along an open one.
fn nearest_partners(
    pos: &dyn Fn(u32) -> DVec3,
    big: &[u32],
    small: &[u32],
    closed: bool,
) -> Option<Vec<usize>> {
    let m = small.len();
    // A point midway between two neighbouring points of the smaller end
    // joins the later one in the bridge's direction
    // (BRP-uneven-4-6-s1, BRP-cluster2-vs-1).
    let partner: Vec<usize> = big
        .iter()
        .map(|&v| {
            let d = |x: usize| pos(v).distance(pos(small[x]));
            let best = (0..m).map(d).fold(f64::INFINITY, f64::min);
            let tied: Vec<usize> = (0..m)
                .filter(|&x| d(x) <= best + best.max(1.) * TIE)
                .collect();
            let later = |&&x: &&usize| closed || x > 0;
            tied.iter()
                .filter(later)
                .find(|&&x| tied.contains(&((x + m - 1) % m)))
                .or(tied.first())
                .copied()
        })
        .collect::<Option<_>>()?;
    in_order(&partner, small.len(), closed).then_some(partner)
}

/// Partners step on by 0 or 1 point per column and cover the smaller end
/// once: round a closed loop, or from its first point to its last.
fn in_order(partner: &[usize], m: usize, closed: bool) -> bool {
    let n = partner.len();
    if closed {
        let step = |i: usize| (partner[(i + 1) % n] + m - partner[i]) % m;
        (0..n).all(|i| step(i) <= 1) && (0..n).map(step).sum::<usize>() == m
    } else {
        partner.first() == Some(&0)
            && partner.last() == Some(&(m - 1))
            && partner.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1)
    }
}

/// `k` of `n` columns shared out over `m` points: the nearest whole point
/// to the even share, halves rounding up.
fn share(k: usize, n: usize, m: usize) -> usize {
    (2 * k * m + n) / (2 * n)
}

/// The smaller end's points shared out evenly over the larger end's
/// points. Open ends meet end to end; closed loops try every start on both
/// and keep the least total distance (`UNEVEN_SEARCH_BUDGET`).
fn even_partners(
    pos: &dyn Fn(u32) -> DVec3,
    big: &[u32],
    small: &[u32],
    closed: bool,
) -> Option<Vec<usize>> {
    let (n, m) = (big.len(), small.len());
    if m == 0 || n < m {
        return None;
    }
    if !closed {
        if m < 2 {
            return None;
        }
        return Some((0..n).map(|k| share(k, n - 1, m - 1)).collect());
    }
    let starts = if n.saturating_mul(n).saturating_mul(m) <= UNEVEN_SEARCH_BUDGET {
        n
    } else {
        1
    };
    let mut best: Option<(f64, Vec<usize>)> = None;
    for big_start in 0..starts {
        for small_start in 0..m {
            let partner: Vec<usize> = (0..n)
                .map(|k| (share((k + n - big_start) % n, n, m) + small_start) % m)
                .collect();
            let c: f64 = partner
                .iter()
                .enumerate()
                .map(|(k, &p)| pos(big[k]).distance(pos(small[p])))
                .sum();
            if best
                .as_ref()
                .is_none_or(|(b, _)| c < b - b.abs().max(1.) * TIE)
            {
                best = Some((c, partner));
            }
        }
    }
    best.map(|(_, p)| p)
}
