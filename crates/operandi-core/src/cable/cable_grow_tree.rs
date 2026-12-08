//! Hierarchy, timing and output geometry for Cable Grow.
//!
//! Ported from qkCableKit `libs/qkgrow/curve_tree.py` and the sampling
//! helpers of `libs/qkgrow/sampling.py` (MIT, Copyright (c) 2026 Leonard
//! Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! A curve is described by its samples: positions spaced evenly along the
//! arc length, index 0 at the start. Where curves touch with their middles
//! they are split, so every piece hangs off the tree by an end; the tree
//! grows outwards from the roots and a child starts exactly when its
//! parent's front reaches the junction. Nothing here depends on Growth, so
//! the op builds it once per input and only lays out the polylines per
//! evaluation.
//!
//! One difference from the kit: Delay Variation draws its per-piece random
//! number from a SplitMix64 hash of (seed, source curve, piece) instead of
//! Python's Mersenne Twister, so the values differ while staying stable
//! when other curves change.
use glam::{DMat3, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const DIR_FROM_ROOT: u32 = 0;
pub const DIR_TO_ROOT: u32 = 1;

pub const ROOT_SELECTION: u32 = 0;
pub const ROOT_LOWEST: u32 = 1;
pub const ROOT_LONGEST: u32 = 2;

/// Timing 0 is Arc Length.
pub const TIMING_NORMALIZED: u32 = 1;
pub const TIMING_SIMULTANEOUS: u32 = 2;

/// Easing 0 is Linear.
pub const EASE_SMOOTH: u32 = 1;
pub const EASE_IN: u32 = 2;
pub const EASE_OUT: u32 = 3;

/// A fixed number of points spread over the grown section.
pub const GROW_STRETCH: u32 = 0;
/// Points sit at their final places, the front runs through them.
pub const GROW_FIXED: u32 = 1;

/// Weight maps written per output point, in this order.
pub const WEIGHT_NAMES: [&str; 5] = [
    "CG_Thickness",
    "CG_Age",
    "CG_Order",
    "CG_Tip",
    "CG_RootDistance",
];

/// Pipe model: a branch carries the cross section of everything above it,
/// so radius goes with the subtree length to the power 1/PIPE_EXPONENT.
const PIPE_EXPONENT: f64 = 2.5;

/// A piece that hasn't started is drawn as this share of its length rather
/// than as coincident points, so its polygon keeps a direction and the
/// polygon count stays put.
pub const COLLAPSE_FRACTION: f64 = 1e-4;

fn dist(a: DVec3, b: DVec3) -> f64 {
    (a - b).length()
}

/// Smallest rotation taking the unit vector `a` onto `b`.
pub fn rotation_between(a: DVec3, b: DVec3) -> DMat3 {
    let c = a.dot(b);
    let v = a.cross(b);
    let s2 = v.length_squared();
    if s2 < 1e-24 {
        if c > 0. {
            return DMat3::IDENTITY;
        }
        let e = if a.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
        let ax = a.cross(e).normalize();
        // 2 ax axᵀ − I.
        return DMat3::from_cols(
            2. * ax.x * ax - DVec3::X,
            2. * ax.y * ax - DVec3::Y,
            2. * ax.z * ax - DVec3::Z,
        );
    }
    let k = (1. - c) / s2;
    let vx = DMat3::from_cols(
        DVec3::new(0., v.z, -v.y),
        DVec3::new(-v.z, 0., v.x),
        DVec3::new(v.y, -v.x, 0.),
    );
    DMat3::IDENTITY + vx + vx * vx * k
}

pub fn ease(t: f64, mode: u32) -> f64 {
    if t <= 0. {
        return 0.;
    }
    if t >= 1. {
        return 1.;
    }
    match mode {
        EASE_SMOOTH => t * t * (3. - 2. * t),
        EASE_IN => t * t,
        EASE_OUT => 1. - (1. - t) * (1. - t),
        _ => t,
    }
}

/// Points spaced evenly along the arc length of a polyline, its length and
/// the arc fraction of every input point.
pub fn polyline_samples(positions: &[DVec3], count: usize) -> (Vec<DVec3>, f64, Vec<f64>) {
    let mut cum = vec![0.];
    for w in positions.windows(2) {
        cum.push(cum[cum.len() - 1] + dist(w[0], w[1]));
    }
    let total = cum[cum.len() - 1];
    if total <= 1e-12 || positions.len() < 2 {
        return (positions.to_vec(), 0., vec![0.; positions.len()]);
    }
    let fracs = cum.iter().map(|c| c / total).collect();
    let mut samples = Vec::with_capacity(count);
    let mut seg = 0;
    for i in 0..count {
        let target = if count > 1 {
            i as f64 / (count - 1) as f64 * total
        } else {
            0.
        };
        while seg < cum.len() - 2 && cum[seg + 1] < target {
            seg += 1;
        }
        let span = cum[seg + 1] - cum[seg];
        let t = if span <= 1e-12 {
            0.
        } else {
            (target - cum[seg]) / span
        };
        samples.push(positions[seg].lerp(positions[seg + 1], t));
    }
    (samples, total, fracs)
}

/// Whether a curve is closed: its first and last samples coincide.
pub fn is_closed_by_geometry(samples: &[DVec3], length: f64) -> bool {
    samples.len() >= 3
        && length > 0.
        && dist(samples[0], samples[samples.len() - 1]) <= (length * 1e-6).max(1e-9)
}

fn closest_on_segment(pos: DVec3, samples: &[DVec3], i: usize) -> (f64, f64) {
    let (a, b) = (samples[i], samples[i + 1]);
    let ab = b - a;
    let denom = ab.length_squared();
    let t = if denom <= 1e-18 {
        0.
    } else {
        ((pos - a).dot(ab) / denom).clamp(0., 1.)
    };
    (
        pos.distance_squared(a + ab * t),
        (i as f64 + t) / (samples.len() - 1) as f64,
    )
}

fn closest_over(
    pos: DVec3,
    samples: &[DVec3],
    indices: impl IntoIterator<Item = usize>,
) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    for i in indices {
        let (d2, f) = closest_on_segment(pos, samples, i);
        if best.is_none_or(|b| d2 < b.0) {
            best = Some((d2, f));
        }
    }
    best.map(|(d2, f)| (d2.sqrt(), f))
}

/// A curve, or a piece of one, with its place in the tree.
#[derive(Clone, Debug)]
pub struct Piece {
    pub index: usize,
    /// Evenly spaced by arc length.
    pub samples: Vec<DVec3>,
    pub length: f64,
    pub closed: bool,
    /// Picked as a root (Root Mode Selection).
    pub marked: bool,
    /// The input curve it comes from (its element order).
    pub entry: usize,
    /// Running number of the piece within its curve.
    pub piece: usize,
    /// The source curve (before splitting).
    pub source: usize,
    /// Where this piece lies on its input curve.
    pub span_lo: f64,
    pub span_hi: f64,
    pub parent: Option<usize>,
    /// The junction's arc fraction on the parent.
    pub parent_frac: f64,
    /// The junction is at the end (fraction 1).
    pub reversed: bool,
    pub depth: usize,
    pub birth: f64,
    pub duration: f64,
    /// A root against its will: no parent found.
    pub orphan: bool,
    bounds: (DVec3, DVec3),
}

impl Piece {
    pub fn new(index: usize, samples: Vec<DVec3>, length: f64, closed: bool, marked: bool) -> Self {
        let bounds = samples.iter().fold(
            (
                samples.first().copied().unwrap_or_default(),
                samples.first().copied().unwrap_or_default(),
            ),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        Self {
            index,
            samples,
            length,
            closed,
            marked,
            entry: index,
            piece: 0,
            source: index,
            span_lo: 0.,
            span_hi: 1.,
            parent: None,
            parent_frac: 0.,
            reversed: false,
            depth: 0,
            birth: 0.,
            duration: 1.,
            orphan: false,
            bounds,
        }
    }
    pub fn is_root(&self) -> bool {
        self.parent.is_none()
    }
    fn bounds_overlap(&self, other: &Piece, margin: f64) -> bool {
        let (la, ha) = self.bounds;
        let (lb, hb) = other.bounds;
        (0..3).all(|i| ha[i] + margin >= lb[i] && hb[i] + margin >= la[i])
    }
    /// Position at an arc fraction, linear between samples.
    pub fn pos_at(&self, frac: f64) -> DVec3 {
        let n = self.samples.len();
        match n {
            0 => DVec3::ZERO,
            1 => self.samples[0],
            _ => {
                let f = frac.clamp(0., 1.) * (n - 1) as f64;
                let i = f as usize;
                if i >= n - 1 {
                    self.samples[n - 1]
                } else {
                    self.samples[i].lerp(self.samples[i + 1], f - i as f64)
                }
            }
        }
    }
    fn start_pos(&self) -> DVec3 {
        self.samples.first().copied().unwrap_or_default()
    }
    fn end_pos(&self) -> DVec3 {
        self.samples.last().copied().unwrap_or_default()
    }
    /// Unit tangent (direction of rising fraction) from the samples.
    pub fn tangent_at(&self, frac: f64) -> Option<DVec3> {
        let n = self.samples.len();
        if n < 2 {
            return None;
        }
        let h = 1. / (n - 1) as f64;
        (self.pos_at((frac + h).min(1.)) - self.pos_at((frac - h).max(0.))).try_normalize()
    }
}

/// Rigid motion carrying a child stub from its junction on the parent to
/// the parent's growing front: parallel transport of the tangent, then
/// the junction moved onto the front. p' = now + R (p − goal).
pub fn ride_transform(
    parent: &Piece,
    frac_junction: f64,
    frac_front: f64,
) -> (DMat3, DVec3, DVec3) {
    const STEPS: usize = 48;
    let goal = parent.pos_at(frac_junction);
    let now = parent.pos_at(frac_front);
    let mut rot = DMat3::IDENTITY;
    if let Some(mut prev) = parent.tangent_at(frac_junction)
        && (frac_front - frac_junction).abs() > 1e-12
    {
        for k in 1..=STEPS {
            let f = frac_junction + (frac_front - frac_junction) * k as f64 / STEPS as f64;
            if let Some(t) = parent.tangent_at(f) {
                rot = rotation_between(prev, t) * rot;
                prev = t;
            }
        }
    }
    (rot, goal, now)
}

type Key = (i64, i64, i64);

/// Coarse hash grid over the samples and segments of all pieces; it only
/// narrows the search, distances are measured exactly afterwards.
struct Grid {
    cell: f64,
    buckets: HashMap<Key, BTreeSet<usize>>,
    segments: HashMap<Key, BTreeMap<usize, Vec<usize>>>,
}

impl Grid {
    fn new(pieces: &[Piece], tolerance: f64) -> Self {
        let spacing = pieces
            .iter()
            .filter(|c| c.samples.len() > 1 && c.length > 0.)
            .map(|c| c.length / (c.samples.len() - 1) as f64)
            .fold(0., f64::max);
        let mut g = Self {
            cell: (tolerance + 1.5 * spacing).max(1e-9),
            buckets: HashMap::new(),
            segments: HashMap::new(),
        };
        for c in pieces {
            if c.samples.len() < 2 {
                continue;
            }
            for (i, &p) in c.samples.iter().enumerate() {
                let k = g.key(p);
                g.buckets.entry(k).or_default().insert(c.index);
                if i < c.samples.len() - 1 {
                    g.segments
                        .entry(k)
                        .or_default()
                        .entry(c.index)
                        .or_default()
                        .push(i);
                }
            }
        }
        g
    }
    fn key(&self, p: DVec3) -> Key {
        let c = self.cell;
        (
            (p.x / c).floor() as i64,
            (p.y / c).floor() as i64,
            (p.z / c).floor() as i64,
        )
    }
    fn around(&self, p: DVec3) -> impl Iterator<Item = Key> {
        let (x, y, z) = self.key(p);
        (-1..=1).flat_map(move |dx| {
            (-1..=1).flat_map(move |dy| (-1..=1).map(move |dz| (x + dx, y + dy, z + dz)))
        })
    }
    fn candidates(&self, p: DVec3, exclude: usize, into: &mut BTreeSet<usize>) {
        for k in self.around(p) {
            if let Some(hit) = self.buckets.get(&k) {
                into.extend(hit.iter().copied().filter(|&i| i != exclude));
            }
        }
    }
    /// Nearest point on `c`, over the segments near `p` only.
    fn closest(&self, p: DVec3, c: &Piece) -> Option<(f64, f64)> {
        let mut idx = Vec::new();
        for k in self.around(p) {
            if let Some(found) = self.segments.get(&k).and_then(|m| m.get(&c.index)) {
                idx.extend_from_slice(found);
            }
        }
        if idx.is_empty() {
            return None;
        }
        closest_over(p, &c.samples, idx)
    }
}

/// Contact points between two pieces, one (fraction on a, fraction on b,
/// distance) per connected contact region.
fn contacts(a: &Piece, b: &Piece, tolerance: f64, grid: &Grid) -> Vec<(f64, f64, f64)> {
    let n = a.samples.len();
    if n < 2 || b.samples.len() < 2 {
        return Vec::new();
    }
    // The closest approach rarely sits on a sample: half a spacing margin.
    let detect = tolerance + a.length / (n - 1) as f64 * 0.5;
    let (lo, hi) = b.bounds;
    let (lo, hi) = (lo - DVec3::splat(detect), hi + DVec3::splat(detect));
    let measured: Vec<f64> = a
        .samples
        .iter()
        .map(|&p| {
            if p.cmplt(lo).any() || p.cmpgt(hi).any() {
                f64::INFINITY
            } else {
                grid.closest(p, b).map_or(f64::INFINITY, |h| h.0)
            }
        })
        .collect();
    let mut runs = Vec::new();
    let mut cur: Option<(usize, usize)> = None;
    for (i, &d) in measured.iter().enumerate() {
        if d <= detect {
            cur = Some(cur.map_or((i, i), |(s, _)| (s, i)));
        } else if let Some(r) = cur.take() {
            runs.push(r);
        }
    }
    runs.extend(cur);
    let mut out = Vec::new();
    for (lo, hi) in runs {
        let best_i = (lo..=hi)
            .min_by(|&x, &y| measured[x].total_cmp(&measured[y]))
            .unwrap_or(lo);
        if let Some(c) = refine_contact(a, b, best_i, n, grid)
            && c.2 <= tolerance
        {
            out.push(c);
        }
    }
    out
}

/// The contact between two samples, narrowed down.
fn refine_contact(
    a: &Piece,
    b: &Piece,
    index: usize,
    count: usize,
    grid: &Grid,
) -> Option<(f64, f64, f64)> {
    let step = 1. / (count - 1) as f64;
    let mut lo = ((index as f64 - 1.) * step).max(0.);
    let mut hi = ((index as f64 + 1.) * step).min(1.);
    let mut best: Option<(f64, f64, f64)> = None;
    for _ in 0..3 {
        let span = (hi - lo) / 8.;
        for k in 0..9 {
            let fa = lo + span * k as f64;
            if let Some(h) = grid.closest(a.pos_at(fa), b)
                && best.is_none_or(|bb| h.0 < bb.2)
            {
                best = Some((fa, h.1, h.0));
            }
        }
        let b0 = best?.0;
        lo = (b0 - span).max(0.);
        hi = (b0 + span).min(1.);
    }
    best
}

/// Per piece, the fractions where it has to be cut: only where two pieces
/// cross with their middles; the shorter one is cut.
fn split_points(pieces: &[Piece], tolerance: f64) -> BTreeMap<usize, Vec<f64>> {
    let grid = Grid::new(pieces, tolerance);
    let mut points: BTreeMap<usize, Vec<f64>> =
        pieces.iter().map(|c| (c.index, Vec::new())).collect();
    let mut checked = BTreeSet::new();
    for a in pieces {
        if a.samples.len() < 2 {
            continue;
        }
        let mut near = BTreeSet::new();
        for &p in &a.samples {
            grid.candidates(p, a.index, &mut near);
        }
        for bi in near {
            if !checked.insert((a.index.min(bi), a.index.max(bi))) {
                continue;
            }
            let b = &pieces[bi];
            if !a.bounds_overlap(b, tolerance) {
                continue;
            }
            for (fa, fb, _) in contacts(a, b, tolerance, &grid) {
                let a_inner = tolerance < fa * a.length && fa * a.length < a.length - tolerance;
                let b_inner = tolerance < fb * b.length && fb * b.length < b.length - tolerance;
                if !(a_inner && b_inner) {
                    continue;
                }
                let a_wins = a.length > b.length || (a.length == b.length && a.index <= b.index);
                if a_wins {
                    points.entry(b.index).or_default().push(fb);
                } else {
                    points.entry(a.index).or_default().push(fa);
                }
            }
        }
    }
    points
}

fn merge_fractions(fractions: &[f64], c: &Piece, tolerance: f64) -> Vec<f64> {
    let limit = tolerance / c.length.max(1e-9);
    let mut s = fractions.to_vec();
    s.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for f in s {
        if out.last().is_some_and(|&l| f - l <= limit) {
            continue;
        }
        out.push(f);
    }
    out
}

fn apply_cuts(
    pieces: &[Piece],
    points: &BTreeMap<usize, Vec<f64>>,
    tolerance: f64,
) -> (Vec<Piece>, usize) {
    let mut out = Vec::new();
    let mut split = 0;
    for c in pieces {
        let cuts = merge_fractions(points.get(&c.index).map_or(&[][..], |v| v), c, tolerance);
        if cuts.is_empty() || c.closed {
            out.push(clone_piece(c, 0., 1., out.len(), 0));
            continue;
        }
        split += 1;
        let mut bounds = vec![0.];
        bounds.extend(cuts);
        bounds.push(1.);
        let mut no = 0;
        for w in bounds.windows(2) {
            if (w[1] - w[0]) * c.length <= tolerance {
                continue;
            }
            out.push(clone_piece(c, w[0], w[1], out.len(), no));
            no += 1;
        }
    }
    for (i, c) in out.iter_mut().enumerate() {
        c.index = i;
    }
    (out, split)
}

/// A piece of a piece between two arc fractions (the sample density of
/// the source, not its sample count).
fn clone_piece(c: &Piece, lo: f64, hi: f64, index: usize, piece_no: usize) -> Piece {
    let span = hi - lo;
    let samples = if span >= 1. - 1e-12 && lo <= 1e-12 {
        c.samples.clone()
    } else {
        let count = 4.max(((c.samples.len() - 1) as f64 * span).ceil() as usize + 1);
        (0..count)
            .map(|k| c.pos_at(lo + span * k as f64 / (count - 1) as f64))
            .collect()
    };
    let mut p = Piece::new(index, samples, c.length * span, c.closed, c.marked);
    p.source = c.source;
    p.piece = piece_no;
    p.entry = c.entry;
    let base_span = c.span_hi - c.span_lo;
    p.span_lo = c.span_lo + base_span * lo;
    p.span_hi = c.span_lo + base_span * hi;
    p
}

fn pick_roots(pieces: &[Piece], mut root_mode: u32, root_axis: usize) -> BTreeSet<usize> {
    if pieces.is_empty() {
        return BTreeSet::new();
    }
    if root_mode == ROOT_SELECTION {
        let marked: Vec<&Piece> = pieces.iter().filter(|c| c.marked).collect();
        // Everything marked is no selection at all.
        if !marked.is_empty() && marked.len() < pieces.len() {
            // One piece per source curve: the longest.
            let mut by_source: BTreeMap<usize, &Piece> = BTreeMap::new();
            for c in marked {
                let e = by_source.entry(c.source).or_insert(c);
                if c.length > e.length {
                    *e = c;
                }
            }
            return by_source.values().map(|c| c.index).collect();
        }
        root_mode = ROOT_LOWEST;
    }
    if root_mode == ROOT_LONGEST {
        // Python's max keeps the first of equals.
        let mut best = &pieces[0];
        for c in &pieces[1..] {
            if c.length > best.length {
                best = c;
            }
        }
        return BTreeSet::from([best.index]);
    }
    let axis = root_axis.min(2);
    let mut best: Option<(f64, usize)> = None;
    for c in pieces {
        for p in [c.start_pos(), c.end_pos()] {
            if best.is_none_or(|b| p[axis] < b.0) {
                best = Some((p[axis], c.index));
            }
        }
    }
    best.map(|b| BTreeSet::from([b.1])).unwrap_or_default()
}

/// A parent candidate: (rank, parent, junction fraction, by the end).
type Candidate = ((f64, f64, usize), usize, f64, bool);

/// The tree, outwards from the roots in waves: every piece looks for its
/// parent among the pieces already in the tree, by either end.
fn find_parents(pieces: &mut [Piece], roots: &mut BTreeSet<usize>, tolerance: f64, grid: &Grid) {
    let mut pending: BTreeSet<usize> = pieces
        .iter()
        .filter(|c| !roots.contains(&c.index) && !c.closed)
        .map(|c| c.index)
        .collect();
    let mut ends: HashMap<usize, Vec<(DVec3, bool, BTreeSet<usize>)>> = HashMap::new();
    let mut watchers: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    for &i in &pending {
        let c = &pieces[i];
        let mut list = Vec::new();
        for (p, is_end) in [(c.start_pos(), false), (c.end_pos(), true)] {
            let mut near = BTreeSet::new();
            grid.candidates(p, i, &mut near);
            for &pi in &near {
                watchers.entry(pi).or_default().insert(i);
            }
            list.push((p, is_end, near));
        }
        ends.insert(i, list);
    }
    let mut assigned: BTreeSet<usize> = roots.clone();
    let mut measured: HashMap<(usize, bool, usize), Option<(f64, f64)>> = HashMap::new();
    let watching =
        |set: &mut dyn Iterator<Item = usize>, pending: &BTreeSet<usize>| -> BTreeSet<usize> {
            let mut found = BTreeSet::new();
            for i in set {
                if let Some(w) = watchers.get(&i) {
                    found.extend(w.iter().copied().filter(|x| pending.contains(x)));
                }
            }
            found
        };
    let mut check = watching(&mut assigned.iter().copied(), &pending);
    while !pending.is_empty() {
        let mut wave = Vec::new();
        for &i in &check {
            let mut best: Option<Candidate> = None;
            for (p, is_end, near) in &ends[&i] {
                for &pi in near {
                    if !assigned.contains(&pi) {
                        continue;
                    }
                    let hit = *measured
                        .entry((i, *is_end, pi))
                        .or_insert_with(|| grid.closest(*p, &pieces[pi]));
                    let Some(hit) = hit else { continue };
                    if hit.0 > tolerance {
                        continue;
                    }
                    // Noise-level differences count as equal: then the
                    // longer parent wins.
                    let q = (hit.0 / tolerance.max(1e-12) * 1e6).round() / 1e6;
                    let rank = (q, -pieces[pi].length, pi);
                    let better = best.as_ref().is_none_or(|b| {
                        rank.0
                            .total_cmp(&b.0.0)
                            .then(rank.1.total_cmp(&b.0.1))
                            .then(rank.2.cmp(&b.0.2))
                            .is_lt()
                    });
                    if better {
                        best = Some((rank, pi, hit.1, *is_end));
                    }
                }
            }
            if let Some(b) = best {
                wave.push((i, b));
            }
        }
        if wave.is_empty() {
            // The rest touches nothing in the tree: the longest left starts
            // a tree of its own.
            let Some(seed) = pending.iter().copied().max_by(|&a, &b| {
                pieces[a]
                    .length
                    .total_cmp(&pieces[b].length)
                    .then(b.cmp(&a))
            }) else {
                break;
            };
            roots.insert(seed);
            assigned.insert(seed);
            pending.remove(&seed);
            check = watching(&mut std::iter::once(seed), &pending);
            continue;
        }
        // Commit after the whole wave, so siblings share their parent.
        let mut joined = Vec::new();
        for (i, (_, pi, frac, is_end)) in wave {
            let c = &mut pieces[i];
            c.parent = Some(pi);
            c.parent_frac = frac;
            c.reversed = is_end;
            joined.push(i);
        }
        for i in &joined {
            assigned.insert(*i);
            pending.remove(i);
        }
        check = watching(&mut joined.into_iter(), &pending);
    }
}

/// The shortest piece of a cycle becomes a root.
fn break_cycles(pieces: &mut [Piece], roots: &mut BTreeSet<usize>) {
    for ci in 0..pieces.len() {
        let mut seen = BTreeSet::from([ci]);
        let mut node = ci;
        while let Some(par) = pieces[node].parent {
            if seen.contains(&par) {
                let mut members = Vec::new();
                let mut walk = par;
                loop {
                    members.push(walk);
                    match pieces[walk].parent {
                        Some(p) if p != par => walk = p,
                        _ => break,
                    }
                }
                let weakest = members
                    .into_iter()
                    .min_by(|&a, &b| {
                        pieces[a]
                            .length
                            .total_cmp(&pieces[b].length)
                            .then(a.cmp(&b))
                    })
                    .unwrap_or(par);
                pieces[weakest].parent = None;
                pieces[weakest].reversed = false;
                roots.insert(weakest);
                break;
            }
            seen.insert(par);
            node = par;
        }
    }
}

/// Breadth first from the roots; unreached pieces become roots.
fn assign_depth(pieces: &mut [Piece], roots: &mut BTreeSet<usize>) -> Vec<usize> {
    let mut children: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for c in pieces.iter() {
        if let Some(p) = c.parent {
            children.entry(p).or_default().push(c.index);
        }
    }
    let mut visited = BTreeSet::new();
    let mut queue = Vec::new();
    for &r in roots.iter() {
        pieces[r].depth = 0;
        pieces[r].parent = None;
        visited.insert(r);
        queue.push(r);
    }
    let mut head = 0;
    while head < queue.len() {
        let i = queue[head];
        head += 1;
        for &ch in children.get(&i).map_or(&[][..], |v| v) {
            if visited.insert(ch) {
                pieces[ch].depth = pieces[i].depth + 1;
                queue.push(ch);
            }
        }
    }
    for c in pieces.iter_mut() {
        if !visited.contains(&c.index) {
            c.parent = None;
            c.reversed = false;
            c.depth = 0;
            roots.insert(c.index);
            queue.push(c.index);
        }
    }
    queue
}

/// Which end of a root starts growing: the lower one along the axis; a
/// root lying flat grows away from the end with fewer children.
fn orient_roots(pieces: &mut [Piece], roots: &BTreeSet<usize>, root_axis: usize) {
    let axis = root_axis.min(2);
    for &r in roots {
        let (s, e) = (pieces[r].start_pos()[axis], pieces[r].end_pos()[axis]);
        if (s - e).abs() > 1e-9 {
            pieces[r].reversed = s > e;
            continue;
        }
        let fr: Vec<f64> = pieces
            .iter()
            .filter(|c| c.parent == Some(r))
            .map(|c| c.parent_frac)
            .collect();
        pieces[r].reversed = !fr.is_empty() && fr.iter().sum::<f64>() / (fr.len() as f64) < 0.5;
    }
}

/// A stable random number in [0, 1) per piece, keyed on its source curve
/// and piece number.
pub fn piece_random(p: &Piece, seed: i64) -> f64 {
    let mut z = (seed as u64)
        .wrapping_mul(1_000_003)
        .wrapping_add((p.entry as u64).wrapping_mul(7919))
        .wrapping_add((p.piece as u64).wrapping_mul(131))
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

fn assign_timing(pieces: &mut [Piece], order: &[usize], t: &TreeSettings) -> f64 {
    let mut longest = pieces
        .iter()
        .map(|c| c.length.max(1e-9))
        .fold(1e-9, f64::max);
    if t.timing == TIMING_NORMALIZED {
        longest = 1.;
    }
    for &i in order {
        let jitter = if t.variation > 0. {
            t.variation * piece_random(&pieces[i], t.seed)
        } else {
            0.
        };
        if t.timing == TIMING_SIMULTANEOUS {
            pieces[i].duration = pieces[i].length.max(1e-9);
            pieces[i].birth = jitter * longest;
            continue;
        }
        pieces[i].duration = if t.timing == TIMING_NORMALIZED {
            1.
        } else {
            pieces[i].length.max(1e-9)
        };
        let Some(pi) = pieces[i].parent else {
            pieces[i].birth = jitter * longest;
            continue;
        };
        let par = &pieces[pi];
        let frac = if par.reversed {
            1. - pieces[i].parent_frac
        } else {
            pieces[i].parent_frac
        };
        let step = if t.timing == TIMING_NORMALIZED {
            frac
        } else {
            frac * par.length
        };
        let birth = par.birth + step + (t.delay.max(0.) + jitter) * par.duration;
        pieces[i].birth = birth;
    }
    pieces
        .iter()
        .map(|c| c.birth + c.duration)
        .fold(0., f64::max)
        .max(1e-9)
}

/// What the tree depends on.
#[derive(Clone, Debug)]
pub struct TreeSettings {
    pub tolerance: f64,
    pub root_mode: u32,
    pub root_axis: usize,
    pub timing: u32,
    pub delay: f64,
    pub hierarchy: bool,
    pub variation: f64,
    pub seed: i64,
}

fn build_tree(pieces: &mut [Piece], t: &TreeSettings, grid: Option<&Grid>) -> f64 {
    if pieces.is_empty() {
        return 1.;
    }
    for c in pieces.iter_mut() {
        c.parent = None;
        c.parent_frac = 0.;
        c.reversed = false;
        c.depth = 0;
        c.orphan = false;
    }
    let intended: BTreeSet<usize>;
    let mut roots;
    if t.hierarchy {
        intended = pick_roots(pieces, t.root_mode, t.root_axis);
        roots = intended.clone();
        let own;
        let grid = match grid {
            Some(g) => g,
            None => {
                own = Grid::new(pieces, t.tolerance);
                &own
            }
        };
        find_parents(pieces, &mut roots, t.tolerance, grid);
        break_cycles(pieces, &mut roots);
    } else {
        intended = (0..pieces.len()).collect();
        roots = intended.clone();
    }
    let order = assign_depth(pieces, &mut roots);
    for c in pieces.iter_mut() {
        c.orphan = c.is_root() && !intended.contains(&c.index);
    }
    // Before timing: the root's direction decides how far the front runs
    // to each junction.
    orient_roots(pieces, &roots, t.root_axis);
    assign_timing(pieces, &order, t)
}

/// One cut per orphan touching a connected piece with its middle, at the
/// contact closest to the root.
fn orphan_cuts(pieces: &[Piece], tolerance: f64, grid: &Grid) -> BTreeMap<usize, Vec<f64>> {
    let mut points = BTreeMap::new();
    for o in pieces {
        if !o.orphan || o.closed || o.samples.len() < 2 {
            continue;
        }
        let mut near = BTreeSet::new();
        for &p in &o.samples {
            grid.candidates(p, o.index, &mut near);
        }
        let mut best: Option<((usize, f64, usize), f64)> = None;
        for i in near {
            let other = &pieces[i];
            if other.orphan {
                continue;
            }
            for (f, _, d) in contacts(o, other, tolerance, grid) {
                if !(tolerance < f * o.length && f * o.length < o.length - tolerance) {
                    continue;
                }
                let key = (other.depth, d, other.index);
                let better = best.as_ref().is_none_or(|b| {
                    key.0
                        .cmp(&b.0.0)
                        .then(key.1.total_cmp(&b.0.1))
                        .then(key.2.cmp(&b.0.2))
                        .is_lt()
                });
                if better {
                    best = Some((key, f));
                }
            }
        }
        if let Some(b) = best {
            points.insert(o.index, vec![b.1]);
        }
    }
    points
}

/// Split, build the tree, cut orphans and build again. Returns the pieces,
/// the total duration and how many curves were split.
pub fn prepare(curves: &[Piece], t: &TreeSettings) -> (Vec<Piece>, f64, usize) {
    if !t.hierarchy {
        let mut pieces: Vec<Piece> = curves
            .iter()
            .enumerate()
            .map(|(i, c)| clone_piece(c, 0., 1., i, 0))
            .collect();
        let total = build_tree(&mut pieces, t, None);
        return (pieces, total, 0);
    }
    let (mut pieces, mut count) = if curves.len() < 2 {
        (curves.to_vec(), 0)
    } else {
        let points = split_points(curves, t.tolerance);
        if points.values().all(Vec::is_empty) {
            (curves.to_vec(), 0)
        } else {
            apply_cuts(curves, &points, t.tolerance)
        }
    };
    let grid = Grid::new(&pieces, t.tolerance);
    let mut total = build_tree(&mut pieces, t, Some(&grid));
    let extra = orphan_cuts(&pieces, t.tolerance, &grid);
    if !extra.is_empty() {
        let (p, n) = apply_cuts(&pieces, &extra, t.tolerance);
        pieces = p;
        count += n;
        total = build_tree(&mut pieces, t, None);
    }
    (pieces, total, count)
}

/// The front starts at fraction 0 and runs towards 1.
pub fn grows_from_start(c: &Piece, direction: u32) -> bool {
    (direction == DIR_TO_ROOT) == c.reversed
}

fn effective_birth(c: &Piece, total: f64, direction: u32) -> f64 {
    if direction == DIR_TO_ROOT {
        total - (c.birth + c.duration)
    } else {
        c.birth
    }
}

/// Visible share of the piece, 0..1, at the (already eased) growth.
pub fn progress(c: &Piece, growth: f64, total: f64, direction: u32) -> f64 {
    ((growth * total - effective_birth(c, total, direction)) / c.duration.max(1e-9)).clamp(0., 1.)
}

fn segment_count(p: &Piece, segments: usize, segment_length: f64) -> usize {
    if segment_length > 0. {
        return 1.max((p.length / segment_length).round() as usize);
    }
    1.max((segments as f64 * (p.span_hi - p.span_lo).max(0.)).round() as usize)
}

/// Piece fractions of the output points at progress `local`, in piece
/// order; the window runs from `tail` to `local`.
pub fn polyline_fractions(
    p: &Piece,
    local: f64,
    direction: u32,
    segments: usize,
    mode: u32,
    tail: f64,
    segment_length: f64,
) -> Vec<f64> {
    let from_start = grows_from_start(p, direction);
    let count = segment_count(p, segments, segment_length) + 1;
    let hi = local.clamp(COLLAPSE_FRACTION, 1.);
    let lo = tail.max(0.).min(hi - COLLAPSE_FRACTION);
    let to_curve = |u: f64| if from_start { u } else { 1. - u };
    let mut f: Vec<f64> = if mode != GROW_FIXED || (lo <= 0. && hi >= 1.) {
        (0..count)
            .map(|i| to_curve(lo + (hi - lo) * i as f64 / (count - 1) as f64))
            .collect()
    } else {
        let mut v = vec![to_curve(lo)];
        v.extend(
            (0..count)
                .map(|i| i as f64 / (count - 1) as f64)
                .filter(|&u| lo < u && u < hi)
                .map(to_curve),
        );
        v.push(to_curve(hi));
        v
    };
    if !from_start {
        f.reverse();
    }
    f
}

/// Static per-tree numbers behind the weight maps.
pub struct WeightContext {
    pub terminal: Vec<bool>,
    junction_arc: Vec<f64>,
    carried: Vec<(Vec<f64>, Vec<f64>)>,
    max_subtree: f64,
    max_arc: f64,
    max_depth: usize,
}

/// Arc fraction measured from the junction with the parent.
fn tree_fraction(c: &Piece, frac: f64) -> f64 {
    if c.reversed { 1. - frac } else { frac }
}

pub fn weight_context(pieces: &[Piece]) -> WeightContext {
    let n = pieces.len();
    let mut children: Vec<Vec<(f64, usize)>> = vec![Vec::new(); n];
    for c in pieces {
        if let Some(p) = c.parent {
            children[p].push((tree_fraction(&pieces[p], c.parent_frac), c.index));
        }
    }
    let mut subtree = vec![0.; n];
    let mut by_depth: Vec<usize> = (0..n).collect();
    // Python's sort is stable: deepest first, then shallowest first.
    by_depth.sort_by_key(|&i| std::cmp::Reverse(pieces[i].depth));
    for &i in &by_depth {
        subtree[i] = pieces[i].length + children[i].iter().map(|(_, c)| subtree[*c]).sum::<f64>();
    }
    let terminal = children.iter().map(Vec::is_empty).collect();
    let mut shallow: Vec<usize> = (0..n).collect();
    shallow.sort_by_key(|&i| pieces[i].depth);
    let mut junction_arc = vec![0.; n];
    for &i in &shallow {
        if let Some(p) = pieces[i].parent {
            junction_arc[i] = junction_arc[p]
                + tree_fraction(&pieces[p], pieces[i].parent_frac) * pieces[p].length;
        }
    }
    let carried = children
        .iter()
        .map(|ch| {
            let mut pairs = ch.clone();
            pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let fr = pairs.iter().map(|p| p.0).collect();
            let mut suffix = vec![0.; pairs.len() + 1];
            for i in (0..pairs.len()).rev() {
                suffix[i] = suffix[i + 1] + subtree[pairs[i].1];
            }
            (fr, suffix)
        })
        .collect();
    WeightContext {
        terminal,
        max_subtree: subtree.iter().copied().fold(1e-9, f64::max),
        max_arc: (0..n)
            .map(|i| junction_arc[i] + pieces[i].length)
            .fold(1e-9, f64::max),
        max_depth: pieces.iter().map(|c| c.depth).max().unwrap_or(0),
        junction_arc,
        carried,
    }
}

impl WeightContext {
    /// Arc length hanging off the point at tree fraction `u`.
    fn below(&self, c: &Piece, u: f64) -> f64 {
        let (fr, suffix) = &self.carried[c.index];
        let i = fr.partition_point(|&x| x < u);
        (1. - u) * c.length + suffix[i]
    }
}

/// One row of [`WEIGHT_NAMES`] values per output point.
pub fn polyline_weights(
    p: &Piece,
    fractions: &[f64],
    direction: u32,
    ctx: &WeightContext,
    growth: f64,
    total: f64,
) -> Vec<[f64; 5]> {
    let from_start = grows_from_start(p, direction);
    let birth = effective_birth(p, total, direction);
    let duration = p.duration.max(1e-9);
    let order = if ctx.max_depth > 0 {
        p.depth as f64 / ctx.max_depth as f64
    } else {
        0.
    };
    let terminal = ctx.terminal[p.index];
    let ja = ctx.junction_arc[p.index];
    fractions
        .iter()
        .map(|&here| {
            let u = tree_fraction(p, here);
            let ug = if from_start { here } else { 1. - here };
            let thickness = (ctx.below(p, u) / ctx.max_subtree).powf(1. / PIPE_EXPONENT);
            let age = (growth * total - (birth + ug * duration)) / total;
            [
                thickness.clamp(0., 1.),
                age.clamp(0., 1.),
                order,
                if terminal { u } else { 0. },
                ((ja + u * p.length) / ctx.max_arc).clamp(0., 1.),
            ]
        })
        .collect()
}

/// Values at the control points (source fractions `node_fracs`) onto the
/// source fractions `u_list`, linearly; clamped outside the supports.
pub fn interp_fraction_values<const D: usize>(
    node_fracs: &[f64],
    values: &[Option<[f64; D]>],
    u_list: &[f64],
) -> Option<Vec<[f64; D]>> {
    let mut nodes: Vec<(f64, [f64; D])> = node_fracs
        .iter()
        .zip(values)
        .filter_map(|(&f, v)| v.map(|v| (f, v)))
        .collect();
    if nodes.is_empty() {
        return None;
    }
    nodes.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(
        u_list
            .iter()
            .map(|&u| {
                let i = nodes.partition_point(|n| n.0 <= u);
                if i == 0 {
                    nodes[0].1
                } else if i >= nodes.len() {
                    nodes[nodes.len() - 1].1
                } else {
                    let ((x0, v0), (x1, v1)) = (nodes[i - 1], nodes[i]);
                    let w = if x1 <= x0 { 0. } else { (u - x0) / (x1 - x0) };
                    std::array::from_fn(|c| v0[c] + w * (v1[c] - v0[c]))
                }
            })
            .collect(),
    )
}

/// Fraction per control point along the chord length.
pub fn chord_fractions(positions: &[DVec3]) -> Vec<f64> {
    let mut acc = vec![0.];
    for w in positions.windows(2) {
        acc.push(acc[acc.len() - 1] + dist(w[0], w[1]));
    }
    let total = acc[acc.len() - 1];
    if total <= 0. {
        return vec![0.; positions.len()];
    }
    acc.iter().map(|a| a / total).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: DVec3, b: DVec3, n: usize) -> Vec<DVec3> {
        (0..n)
            .map(|i| a.lerp(b, i as f64 / (n - 1) as f64))
            .collect()
    }
    fn piece(i: usize, pts: Vec<DVec3>) -> Piece {
        let len = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
        Piece::new(i, pts, len, false, false)
    }
    fn settings() -> TreeSettings {
        TreeSettings {
            tolerance: 0.01,
            root_mode: ROOT_LOWEST,
            root_axis: 1,
            timing: 0,
            delay: 0.,
            hierarchy: true,
            variation: 0.,
            seed: 0,
        }
    }

    #[test]
    fn a_branch_starts_when_the_trunk_reaches_it() {
        // Trunk up Y (drawn top down), a branch from its middle.
        let trunk = piece(0, line(DVec3::new(0., 2., 0.), DVec3::ZERO, 49));
        let branch = piece(1, line(DVec3::new(0., 1., 0.), DVec3::new(1., 1., 0.), 49));
        let (p, total, _) = prepare(&[trunk, branch], &settings());
        assert_eq!(p.len(), 2);
        assert!(p[0].reversed, "the trunk grows from its low end");
        assert_eq!(p[1].parent, Some(0));
        assert!((p[1].birth - 1.).abs() < 1e-6, "{}", p[1].birth);
        assert!((total - 2.).abs() < 1e-6);
        assert_eq!(progress(&p[1], 0.5, total, DIR_FROM_ROOT), 0.);
        assert!((progress(&p[1], 0.75, total, DIR_FROM_ROOT) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_stroke_through_the_trunk_is_split_into_two_branches() {
        let trunk = piece(0, line(DVec3::ZERO, DVec3::new(0., 3., 0.), 64));
        let cross = piece(
            1,
            line(DVec3::new(-1., 1.5, 0.), DVec3::new(1., 1.5, 0.), 48),
        );
        let (p, _, count) = prepare(&[trunk, cross], &settings());
        assert_eq!(count, 1);
        assert_eq!(p.len(), 3);
        assert!(p[1].parent == Some(0) && p[2].parent == Some(0));
        assert!((p[1].birth - 1.5).abs() < 0.01 && (p[2].birth - 1.5).abs() < 0.01);
    }

    #[test]
    fn stretch_keeps_its_point_count_and_fixed_runs_through() {
        let c = piece(0, line(DVec3::ZERO, DVec3::X, 33));
        let a = polyline_fractions(&c, 0., DIR_FROM_ROOT, 8, GROW_STRETCH, 0., 0.);
        let b = polyline_fractions(&c, 0.5, DIR_FROM_ROOT, 8, GROW_STRETCH, 0., 0.);
        assert_eq!(a.len(), 9);
        assert_eq!(b.len(), 9);
        assert!((a[8] - COLLAPSE_FRACTION).abs() < 1e-12);
        let f = polyline_fractions(&c, 0.5, DIR_FROM_ROOT, 8, GROW_FIXED, 0., 0.);
        assert_eq!(f, vec![0., 0.125, 0.25, 0.375, 0.5]);
    }

    #[test]
    fn rotation_between_turns_a_onto_b() {
        for (a, b) in [
            (DVec3::X, DVec3::Y),
            (DVec3::X, -DVec3::X),
            (DVec3::Z, DVec3::new(0.6, 0., 0.8)),
        ] {
            assert!((rotation_between(a, b) * a - b).length() < 1e-12);
        }
    }

    #[test]
    fn weights_thin_out_towards_the_tips() {
        let trunk = piece(0, line(DVec3::ZERO, DVec3::new(0., 2., 0.), 49));
        let branch = piece(1, line(DVec3::new(0., 1., 0.), DVec3::new(1., 1., 0.), 49));
        let (p, total, _) = prepare(&[trunk, branch], &settings());
        let ctx = weight_context(&p);
        let w = polyline_weights(&p[0], &[0., 1.], DIR_FROM_ROOT, &ctx, 1., total);
        assert!((w[0][0] - 1.).abs() < 1e-12 && w[1][0] < 1e-9);
        assert!(!ctx.terminal[0] && ctx.terminal[1]);
    }
}
