//! Cross-section profiles of single cables (Cable Geometry).
//!
//! Ported from qkCableKit `libs/qkcable/geo/profiles.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! A profile is a closed contour in the cable's cross-section, in units of
//! the cable radius R, where R is half the height: X runs across the cable
//! (the frame's binormal, the width), Y up (the frame's normal, the Up
//! Vector side). Ring point j of a tube is centre + R (X_j b + Y_j n), so
//! every radius source scales the profile uniformly.
//!
//! The contour runs clockwise (X right, Y up) from the bottom, the order of
//! the round rings. Insets (bevels, walls, the inside of a stripped
//! insulation) are true inward offsets of the contour, not scalings.
//! Under subdivision the ring points are control points whose limit curve
//! runs through the contour (cyclic cubic B-spline limit (P₋ + 4P + P₊)/6).
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::{Arc, LazyLock, Mutex};

use crate::cable_sections::OutputKind;

/// The profile kinds, in the order the Profile choice lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProfileKind {
    Round,
    FlatOval,
    Rectangle,
    Twin,
    Ribbon,
    Custom,
}
impl ProfileKind {
    pub fn from_index(i: u32) -> Self {
        match i {
            1 => Self::FlatOval,
            2 => Self::Rectangle,
            3 => Self::Twin,
            4 => Self::Ribbon,
            5 => Self::Custom,
            _ => Self::Round,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Round => "Round",
            Self::FlatOval => "Flat Oval",
            Self::Rectangle => "Rectangle",
            Self::Twin => "Twin",
            Self::Ribbon => "Ribbon",
            Self::Custom => "Custom",
        }
    }
}

const TWIN_CENTRE: f64 = 1.1;
const TWIN_WEB: f64 = 0.45;
const RIBBON_PITCH: f64 = 1.6;
const DENSE: f64 = 2000.;
const CURVE_SHARE: f64 = 0.5;
const MAX_DENSITY: f64 = 4.;
const MIN_POINTS: usize = 8;
const MAX_POINTS: usize = 256;
const MIN_CORNER: f64 = 0.04;
const MIN_WEB: f64 = 0.06;
const RIBBON_POINTS_PER_LOBE: usize = 10;

type P2 = [f64; 2];
type Contour = Arc<Vec<P2>>;
type ProfileCache = Mutex<Vec<(Key, Arc<Profile>)>>;

#[derive(Clone, Copy, Debug)]
enum Piece {
    Arc {
        cx: f64,
        cy: f64,
        r: f64,
        a0: f64,
        a1: f64,
    },
    Line {
        p0: P2,
        p1: P2,
    },
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn len2(a: P2) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}
fn lerp2(a: P2, b: P2, f: f64) -> P2 {
    [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])]
}

/// Round lobes (radius `rho`, centres on y = 0) joined by a band |y| ≤
/// `band`: Flat Oval (two lobes), Twin (a web) and Ribbon (valleys).
fn pieces_lobes(c: &[f64], rho: f64, band: f64) -> Vec<Piece> {
    let n = c.len();
    let band = band.clamp(0., rho);
    let yv: Vec<f64> = (0..n - 1)
        .map(|k| {
            let g = c[k + 1] - c[k];
            let v = if rho > 0.5 * g {
                (rho * rho - 0.25 * g * g).sqrt()
            } else {
                -1.
            };
            v.max(band).min(rho)
        })
        .collect();
    let ang = |y: f64| (y / rho).clamp(-1., 1.).asin();
    let half_chord = |y: f64| (rho * rho - y * y).max(0.).sqrt();
    let arc = |cx: f64, a0: f64, a1: f64| Piece::Arc {
        cx,
        cy: 0.,
        r: rho,
        a0,
        a1,
    };
    let last = yv[n - 2];
    let mut pcs = vec![arc(c[n - 1], -(PI - ang(last)), PI - ang(last))];
    for k in (0..n - 1).rev() {
        let (y, w) = (yv[k], half_chord(yv[k]));
        pcs.push(Piece::Line {
            p0: [c[k + 1] - w, y],
            p1: [c[k] + w, y],
        });
        if k > 0 {
            pcs.push(arc(c[k], ang(yv[k]), PI - ang(yv[k - 1])));
        }
    }
    pcs.push(arc(c[0], ang(yv[0]), TAU - ang(yv[0])));
    for k in 0..n - 1 {
        let (y, w) = (yv[k], half_chord(yv[k]));
        pcs.push(Piece::Line {
            p0: [c[k] + w, -y],
            p1: [c[k + 1] - w, -y],
        });
        if k + 1 < n - 1 {
            pcs.push(arc(c[k + 1], PI + ang(yv[k]), TAU - ang(yv[k + 1])));
        }
    }
    pcs
}

fn pieces_rectangle(a: f64, h: f64, corner: f64) -> Vec<Piece> {
    let c = corner.max(MIN_CORNER * h).min(h);
    let (sx, sy) = (a - c, h - c);
    let q = FRAC_PI_2;
    let arc = |cx: f64, cy: f64, a0: f64, a1: f64| Piece::Arc {
        cx,
        cy,
        r: c,
        a0,
        a1,
    };
    vec![
        Piece::Line {
            p0: [0., -h],
            p1: [sx, -h],
        },
        arc(sx, -sy, -q, 0.),
        Piece::Line {
            p0: [a, -sy],
            p1: [a, sy],
        },
        arc(sx, sy, 0., q),
        Piece::Line {
            p0: [sx, h],
            p1: [-sx, h],
        },
        arc(-sx, sy, q, 2. * q),
        Piece::Line {
            p0: [-a, sy],
            p1: [-a, -sy],
        },
        arc(-sx, -sy, 2. * q, 3. * q),
        Piece::Line {
            p0: [-sx, -h],
            p1: [0., -h],
        },
    ]
}

fn piece_length(p: &Piece) -> f64 {
    match *p {
        Piece::Arc { r, a0, a1, .. } => (a1 - a0).abs() * r,
        Piece::Line { p0, p1 } => len2(sub(p1, p0)),
    }
}

fn sample_pieces(pcs: &[Piece], counts: &[usize]) -> Vec<P2> {
    let mut out = Vec::new();
    for (pc, &n) in pcs.iter().zip(counts) {
        for i in 0..n {
            let t = i as f64 / n as f64;
            out.push(match *pc {
                Piece::Arc { cx, cy, r, a0, a1 } => {
                    let a = a0 + (a1 - a0) * t;
                    [cx + r * a.cos(), cy + r * a.sin()]
                }
                Piece::Line { p0, p1 } => lerp2(p0, p1, t),
            });
        }
    }
    out
}

fn counts(pcs: &[Piece]) -> Vec<usize> {
    let lengths: Vec<f64> = pcs.iter().map(piece_length).collect();
    let total = lengths.iter().sum::<f64>().max(1e-12);
    lengths
        .iter()
        .map(|l| ((DENSE * l / total).round() as usize).max(2))
        .collect()
}

fn area(p: &[P2]) -> f64 {
    let n = p.len();
    0.5 * (0..n)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
}

fn seg_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    let orient =
        |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let (o1, o2) = (orient(a, b, c), orient(a, b, d));
    let (o3, o4) = (orient(c, d, a), orient(c, d, b));
    (o1 > 0.) != (o2 > 0.)
        && (o3 > 0.) != (o4 > 0.)
        && o1.abs() > 1e-14
        && o2.abs() > 1e-14
        && o3.abs() > 1e-14
        && o4.abs() > 1e-14
}

/// Whether the closed polygon doesn't cross itself.
pub fn simple(p: &[P2]) -> bool {
    let n = p.len();
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if seg_cross(a, b, p[j], p[(j + 1) % n]) {
                return false;
            }
        }
    }
    true
}

/// Why a profile can't be built.
pub type ProfileError = String;

/// A drawn polygon as counter-clockwise points in units of its half
/// height, origin kept (the cable runs through the origin).
fn custom_polygon(points: &[P2]) -> Result<Vec<P2>, ProfileError> {
    if points.len() < 3 {
        return Err("the profile polygon needs at least 3 points".into());
    }
    let mut p: Vec<P2> = vec![points[0]];
    for w in points.windows(2) {
        if len2(sub(w[1], w[0])) > 1e-9 {
            p.push(w[1]);
        }
    }
    if p.len() > 3 && len2(sub(p[0], p[p.len() - 1])) < 1e-9 {
        p.pop();
    }
    let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| {
        (lo.min(q[1]), hi.max(q[1]))
    });
    let half = 0.5 * (hi - lo);
    if half <= 1e-9 {
        return Err("the profile polygon has no height (draw it in the XY plane)".into());
    }
    for q in &mut p {
        q[0] /= half;
        q[1] /= half;
    }
    if area(&p) < 0. {
        p.reverse();
    }
    if !simple(&p) {
        return Err("the profile polygon crosses itself".into());
    }
    Ok(p)
}

/// Ring points on the clockwise polygon `v`: every vertex kept, the rest
/// spread over the edges by length. (edge, fraction) per point.
fn polygon_param(v: &[P2], count: usize) -> Vec<(usize, f64)> {
    let n = v.len();
    let seg: Vec<f64> = (0..n).map(|i| len2(sub(v[(i + 1) % n], v[i]))).collect();
    let extra = count.saturating_sub(n) as f64;
    let total: f64 = seg.iter().sum();
    let share: Vec<f64> = seg.iter().map(|s| s / total * extra).collect();
    let mut k: Vec<usize> = share.iter().map(|s| s.floor() as usize).collect();
    let rest = count.saturating_sub(n) - k.iter().sum::<usize>();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| (share[b] - k[b] as f64).total_cmp(&(share[a] - k[a] as f64)));
    for &i in order.iter().take(rest) {
        k[i] += 1;
    }
    let mut out = Vec::with_capacity(count);
    for (i, &ki) in k.iter().enumerate() {
        for j in 0..=ki {
            out.push((i, j as f64 / (ki + 1) as f64));
        }
    }
    out
}

fn polygon_apply(v: &[P2], param: &[(usize, f64)]) -> Vec<P2> {
    let n = v.len();
    param
        .iter()
        .map(|&(e, f)| lerp2(v[e], v[(e + 1) % n], f))
        .collect()
}

/// Where `count` points sit on the closed dense counter-clockwise outline
/// `d`: by a blend of arc length and turning angle (more points on bends),
/// the density capped at MAX_DENSITY × uniform. Starts at d[0].
fn resample_param(d: &[P2], count: usize) -> Vec<(usize, f64)> {
    let n = d.len();
    let nxt = |i: usize| d[(i + 1) % n];
    let prv = |i: usize| d[(i + n - 1) % n];
    let ds: Vec<f64> = (0..n).map(|i| len2(sub(nxt(i), d[i]))).collect();
    let l = ds.iter().sum::<f64>().max(1e-12);
    let ang: Vec<f64> = (0..n)
        .map(|i| {
            let (ti, to) = (sub(d[i], prv(i)), sub(nxt(i), d[i]));
            if len2(ti) > 1e-12 && ds[i] > 1e-12 {
                (ti[0] * to[1] - ti[1] * to[0])
                    .atan2(ti[0] * to[0] + ti[1] * to[1])
                    .abs()
            } else {
                0.
            }
        })
        .collect();
    let turn: Vec<f64> = (0..n).map(|i| 0.5 * (ang[i] + ang[(i + 1) % n])).collect();
    let t_total = turn.iter().sum::<f64>().max(1e-12);
    let mut w: Vec<f64> = (0..n)
        .map(|i| {
            (1. - CURVE_SHARE) * ds[i] / l
                + CURVE_SHARE * (turn[i] / t_total).min(MAX_DENSITY * ds[i] / l)
        })
        .collect();
    let ws: f64 = w.iter().sum();
    for x in &mut w {
        *x /= ws;
    }
    let mut acc = vec![0.];
    for x in &w {
        acc.push(acc[acc.len() - 1] + x);
    }
    (0..count)
        .map(|k| {
            let target = k as f64 / count as f64;
            let i = acc
                .partition_point(|&a| a <= target)
                .saturating_sub(1)
                .min(n - 1);
            let f = (target - acc[i]) / (acc[i + 1] - acc[i]).max(1e-300);
            (i, f.clamp(0., 1.))
        })
        .collect()
}

fn apply_param(d: &[P2], param: &[(usize, f64)]) -> Vec<P2> {
    let n = d.len();
    param
        .iter()
        .map(|&(i, f)| lerp2(d[i], d[(i + 1) % n], f))
        .collect()
}

/// Counter-clockwise points from p[0] → clockwise, still from p[0].
fn to_clockwise(p: &[P2]) -> Vec<P2> {
    let mut out = Vec::with_capacity(p.len());
    if let Some(&first) = p.first() {
        out.push(first);
        out.extend(p[1..].iter().rev());
    }
    out
}

/// The inverse of the cyclic (1, 4, 1)/6 matrix (control points from the
/// limit points of a closed cubic B-spline), per size.
fn limit_inverse(n: usize) -> Arc<Vec<f64>> {
    static CACHE: LazyLock<Mutex<HashMap<usize, Arc<Vec<f64>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(m) = CACHE.lock().ok().and_then(|c| c.get(&n).cloned()) {
        return m;
    }
    // Gauss-Jordan on [M | I].
    let w = 2 * n;
    let mut a: Vec<f64> = vec![0.; n * w];
    for j in 0..n {
        a[j * w + j] = 4. / 6.;
        a[j * w + (j + n - 1) % n] += 1. / 6.;
        a[j * w + (j + 1) % n] += 1. / 6.;
        a[j * w + n + j] = 1.;
    }
    for col in 0..n {
        let piv = (col..n)
            .max_by(|&x, &y| a[x * w + col].abs().total_cmp(&a[y * w + col].abs()))
            .unwrap_or(col);
        if piv != col {
            for k in 0..w {
                a.swap(col * w + k, piv * w + k);
            }
        }
        let d = a[col * w + col];
        for k in 0..w {
            a[col * w + k] /= d;
        }
        for r in 0..n {
            if r != col {
                let f = a[r * w + col];
                if f != 0. {
                    for k in 0..w {
                        a[r * w + k] -= f * a[col * w + k];
                    }
                }
            }
        }
    }
    let inv: Vec<f64> = (0..n)
        .flat_map(|r| a[r * w + n..r * w + w].to_vec())
        .collect();
    let inv = Arc::new(inv);
    if let Ok(mut c) = CACHE.lock() {
        c.insert(n, inv.clone());
    }
    inv
}

/// Miter offset vectors of a clockwise polygon: moving point j by −d m_j
/// offsets both neighbouring edges inward by exactly d (length ≤ 4).
fn miter(p: &[P2]) -> Vec<P2> {
    let n = p.len();
    let outward = |e: P2| {
        let l = len2(e).max(1e-300);
        [-e[1] / l, e[0] / l]
    };
    (0..n)
        .map(|j| {
            let e_out = sub(p[(j + 1) % n], p[j]);
            let e_in = sub(p[j], p[(j + n - 1) % n]);
            let (n1, n2) = (outward(e_in), outward(e_out));
            let dot = (1. + n1[0] * n2[0] + n1[1] * n2[1]).max(1e-6);
            let m = [(n1[0] + n2[0]) / dot, (n1[1] + n2[1]) / dot];
            let l = len2(m);
            let s = l.min(4.) / l.max(1e-300);
            [m[0] * s, m[1] * s]
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
struct Key {
    kind: ProfileKind,
    points: usize,
    aspect: i64,
    corner: i64,
    conductors: usize,
    rotation: i64,
    custom: Vec<i64>,
}

/// One cross-section; derived contours are cached.
pub struct Profile {
    pub kind: ProfileKind,
    aspect: f64,
    corner: f64,
    n_cond: usize,
    /// Points per ring.
    pub count: usize,
    rotation: f64,
    custom: Option<Vec<P2>>,
    vcw: Vec<P2>,
    miter: Vec<P2>,
    dmax: f64,
    poly_param: Vec<(usize, f64)>,
    counts: Vec<usize>,
    param: Vec<(usize, f64)>,
    /// The farthest contour point from the centre (units of R).
    pub reach: f64,
    cache: Mutex<HashMap<(u8, i64), Contour>>,
    caps: Mutex<HashMap<i64, Arc<Vec<[usize; 3]>>>>,
}

fn q9(x: f64) -> i64 {
    (x * 1e9).round() as i64
}

/// The profile for these settings, cached across evaluations (the caps are
/// triangulated once per setting, not per frame).
#[allow(clippy::too_many_arguments)]
pub fn get(
    kind: ProfileKind,
    points: usize,
    aspect: f64,
    corner: f64,
    conductors: usize,
    rotation_deg: f64,
    custom: Option<&[P2]>,
) -> Result<Arc<Profile>, ProfileError> {
    static CACHE: LazyLock<ProfileCache> = LazyLock::new(|| Mutex::new(Vec::new()));
    let key = Key {
        kind,
        points,
        aspect: q9(aspect),
        corner: q9(corner),
        conductors,
        rotation: q9(rotation_deg),
        custom: custom
            .map(|c| c.iter().flat_map(|p| [q9(p[0]), q9(p[1])]).collect())
            .unwrap_or_default(),
    };
    if let Ok(c) = CACHE.lock()
        && let Some((_, p)) = c.iter().find(|(k, _)| *k == key)
    {
        return Ok(p.clone());
    }
    let p = Arc::new(Profile::new(
        kind,
        points,
        aspect,
        corner,
        conductors,
        rotation_deg,
        custom,
    )?);
    if let Ok(mut c) = CACHE.lock() {
        if c.len() > 16 {
            c.clear();
        }
        c.push((key, p.clone()));
    }
    Ok(p)
}

impl Profile {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        kind: ProfileKind,
        points: usize,
        aspect: f64,
        corner: f64,
        conductors: usize,
        rotation_deg: f64,
        custom: Option<&[P2]>,
    ) -> Result<Self, ProfileError> {
        let n_cond = conductors.max(1);
        let mut n = points;
        if kind == ProfileKind::Ribbon {
            n = n.max(RIBBON_POINTS_PER_LOBE * n_cond.max(2));
        }
        let n = (n + n % 2).clamp(MIN_POINTS, MAX_POINTS);
        let mut p = Profile {
            kind,
            aspect: aspect.max(1.),
            corner: corner.clamp(0., 1.),
            n_cond,
            count: n,
            rotation: rotation_deg.to_radians(),
            custom: None,
            vcw: Vec::new(),
            miter: Vec::new(),
            dmax: 0.,
            poly_param: Vec::new(),
            counts: Vec::new(),
            param: Vec::new(),
            reach: 1.,
            cache: Mutex::new(HashMap::new()),
            caps: Mutex::new(HashMap::new()),
        };
        match kind {
            ProfileKind::Custom => {
                let raw = custom.ok_or("no profile polygon (part tag qk_profile)")?;
                let mut v = custom_polygon(raw)?;
                if v.len() >= n {
                    v = apply_param(&v, &resample_param(&v, n));
                }
                p.vcw = to_clockwise(&v);
                p.miter = miter(&p.vcw);
                p.poly_param = polygon_param(&p.vcw, n);
                p.custom = Some(v);
                p.dmax = p.largest_inset();
            }
            ProfileKind::Round => return Err("round is not a profile".into()),
            _ => {
                let pcs = p.pieces(0.);
                p.counts = counts(&pcs);
                let dense = sample_pieces(&pcs, &p.counts);
                p.param = resample_param(&dense, n);
            }
        }
        p.reach = p.contour(0.).iter().map(|q| len2(*q)).fold(0., f64::max);
        Ok(p)
    }

    /// The largest inset of a drawn polygon that keeps every edge pointing
    /// its way and the polygon free of crossings (bisection).
    fn largest_inset(&self) -> f64 {
        let (v, m) = (&self.vcw, &self.miter);
        let n = v.len();
        let valid = |d: f64| {
            let w: Vec<P2> = v
                .iter()
                .zip(m)
                .map(|(p, m)| [p[0] - d * m[0], p[1] - d * m[1]])
                .collect();
            (0..n).all(|i| {
                let e = sub(w[(i + 1) % n], w[i]);
                let e0 = sub(v[(i + 1) % n], v[i]);
                e[0] * e0[0] + e[1] * e0[1] > 1e-12
            }) && simple(&w)
                && area(&w) < 0.
        };
        let (mut lo, mut hi) = (0., 0.9);
        if valid(hi) {
            return hi;
        }
        for _ in 0..30 {
            let mid = 0.5 * (lo + hi);
            if valid(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.98 * lo
    }

    fn pieces(&self, d: f64) -> Vec<Piece> {
        let d = d.clamp(0., 0.9);
        let rho = 1. - d;
        match self.kind {
            ProfileKind::FlatOval => {
                let a = self.aspect - 1.;
                pieces_lobes(&[-a, a], rho, rho)
            }
            ProfileKind::Twin => pieces_lobes(
                &[-TWIN_CENTRE, TWIN_CENTRE],
                rho,
                (TWIN_WEB - d).max(MIN_WEB * rho),
            ),
            ProfileKind::Ribbon => {
                let n = self.n_cond.max(2);
                let cx: Vec<f64> = (0..n)
                    .map(|k| (k as f64 - 0.5 * (n as f64 - 1.)) * RIBBON_PITCH)
                    .collect();
                let valley = (1. - 0.25 * RIBBON_PITCH * RIBBON_PITCH).sqrt();
                pieces_lobes(&cx, rho, (valley - d).max(MIN_WEB * rho))
            }
            _ => pieces_rectangle(
                self.aspect - d,
                rho,
                (self.corner - d).max(MIN_CORNER * rho),
            ),
        }
    }

    pub fn name(&self) -> &'static str {
        self.kind.name()
    }

    fn rotate(&self, p: Vec<P2>) -> Vec<P2> {
        if self.rotation == 0. {
            return p;
        }
        let (c, s) = (self.rotation.cos(), self.rotation.sin());
        p.into_iter()
            .map(|q| [q[0] * c - q[1] * s, q[0] * s + q[1] * c])
            .collect()
    }

    /// The contour, clockwise from the bottom, offset inward by `inset`
    /// (units of R).
    pub fn contour(&self, inset: f64) -> Arc<Vec<P2>> {
        let key = (0u8, q9(inset));
        if let Some(c) = self.cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return c;
        }
        let p = if self.custom.is_some() {
            let d = inset.clamp(0., self.dmax);
            let w: Vec<P2> = self
                .vcw
                .iter()
                .zip(&self.miter)
                .map(|(p, m)| [p[0] - d * m[0], p[1] - d * m[1]])
                .collect();
            polygon_apply(&w, &self.poly_param)
        } else {
            let dense = sample_pieces(&self.pieces(inset), &self.counts);
            to_clockwise(&apply_param(&dense, &self.param))
        };
        let p = Arc::new(self.rotate(p));
        if let Ok(mut c) = self.cache.lock() {
            c.insert(key, p.clone());
        }
        p
    }

    /// Ring points: the contour itself for faces, the control points whose
    /// limit curve is the contour under subdivision.
    pub fn ring(&self, inset: f64, kind: OutputKind) -> Arc<Vec<P2>> {
        let q = self.contour(inset);
        if kind == OutputKind::Faces {
            return q;
        }
        let key = (1u8, q9(inset));
        if let Some(c) = self.cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return c;
        }
        let n = q.len();
        let inv = limit_inverse(n);
        let out: Vec<P2> = (0..n)
            .map(|r| {
                let row = &inv[r * n..(r + 1) * n];
                let mut acc = [0., 0.];
                for (w, p) in row.iter().zip(q.iter()) {
                    acc[0] += w * p[0];
                    acc[1] += w * p[1];
                }
                acc
            })
            .collect();
        let out = Arc::new(out);
        if let Ok(mut c) = self.cache.lock() {
            c.insert(key, out.clone());
        }
        out
    }

    /// Triangles (ring indices) closing the contour at `inset`, in the
    /// ring's clockwise order: ear clipping, best ear first, no new points.
    pub fn cap(&self, inset: f64) -> Arc<Vec<[usize; 3]>> {
        let key = q9(inset);
        if let Some(c) = self.caps.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return c;
        }
        let tris = Arc::new(ear_clip(&self.contour(inset)));
        if let Ok(mut c) = self.caps.lock() {
            c.insert(key, tris.clone());
        }
        tris
    }

    /// (X, Y, largest radius) of each conductor at a stripped end, in
    /// units of R.
    pub fn conductors(&self) -> Vec<(f64, f64, f64)> {
        let out: Vec<(f64, f64, f64)> = match self.kind {
            ProfileKind::Twin => vec![(-TWIN_CENTRE, 0., 1.), (TWIN_CENTRE, 0., 1.)],
            ProfileKind::Ribbon => {
                let n = self.n_cond.max(2);
                (0..n)
                    .map(|k| {
                        (
                            (k as f64 - 0.5 * (n as f64 - 1.)) * RIBBON_PITCH,
                            0.,
                            0.45 * RIBBON_PITCH,
                        )
                    })
                    .collect()
            }
            _ => {
                let (half, xc, y) = match &self.custom {
                    Some(v) => {
                        let (x0, x1) = v
                            .iter()
                            .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[0]), b.max(q[0])));
                        let (y0, y1) = v
                            .iter()
                            .fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q[1]), b.max(q[1])));
                        (
                            (0.5 * (x1 - x0) - 1.).max(0.),
                            0.5 * (x1 + x0),
                            0.5 * (y1 + y0),
                        )
                    }
                    None => (self.aspect - 1., 0., 0.),
                };
                let n = if half > 1e-6 { self.n_cond } else { 1 };
                let xs: Vec<f64> = if n == 1 {
                    vec![0.]
                } else {
                    (0..n)
                        .map(|i| -half + 2. * half * i as f64 / (n - 1) as f64)
                        .collect()
                };
                let gap = if n > 1 {
                    2. * half / (n - 1) as f64
                } else {
                    2.
                };
                let r = (0.45 * gap).min(1.);
                xs.into_iter().map(|x| (x + xc, y, r)).collect()
            }
        };
        if self.rotation == 0. {
            return out;
        }
        let (c, s) = (self.rotation.cos(), self.rotation.sin());
        out.into_iter()
            .map(|(x, y, r)| (x * c - y * s, x * s + y * c, r))
            .collect()
    }
}

/// Triangulates the simple clockwise polygon `p` into n − 2 triangles,
/// none degenerate: ears are cut from the true corners only, then each
/// triangle edge running along a straight stretch with points between is
/// fanned from the opposite corner.
pub fn ear_clip(p: &[P2]) -> Vec<[usize; 3]> {
    let n = p.len();
    let scale = p
        .iter()
        .map(|q| q[0].abs().max(q[1].abs()))
        .fold(1e-12, f64::max)
        .powi(2);
    let turn = |j: usize| {
        let (a, b, c) = (p[(j + n - 1) % n], p[j], p[(j + 1) % n]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut corner: Vec<usize> = (0..n).filter(|&j| turn(j).abs() > 1e-12 * scale).collect();
    if corner.len() < 3 {
        corner = (0..n).collect();
    }
    let nxt: HashMap<usize, usize> = (0..corner.len())
        .map(|k| (corner[k], corner[(k + 1) % corner.len()]))
        .collect();
    let between = |a: usize, b: usize| -> Vec<usize> {
        if nxt.get(&a) != Some(&b) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut j = (a + 1) % n;
        while j != b {
            out.push(j);
            j = (j + 1) % n;
        }
        out
    };
    let mut result = Vec::new();
    let mut stack = clip(p, &corner);
    while let Some([a, b, c]) = stack.pop() {
        let mut split = false;
        for (u, v, w) in [(a, b, c), (b, c, a), (c, a, b)] {
            let mid = between(u, v);
            if !mid.is_empty() {
                let mut chain = vec![u];
                chain.extend(mid);
                chain.push(v);
                for k in 0..chain.len() - 1 {
                    stack.push([chain[k], chain[k + 1], w]);
                }
                split = true;
                break;
            }
        }
        if !split {
            result.push([a, b, c]);
        }
    }
    result
}

/// Ear clipping of the clockwise polygon `p` restricted to `subset`.
fn clip(p: &[P2], subset: &[usize]) -> Vec<[usize; 3]> {
    let n = subset.len();
    let mut idx = subset.to_vec();
    let mut tris = Vec::new();
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let min_angle = |a: P2, b: P2, c: P2| {
        let mut out = PI;
        for (p, q, r) in [(a, b, c), (b, c, a), (c, a, b)] {
            let (u, v) = (sub(q, p), sub(r, p));
            let (nu, nv) = (len2(u), len2(v));
            if nu < 1e-15 || nv < 1e-15 {
                return 0.;
            }
            out = f64::min(
                out,
                ((u[0] * v[0] + u[1] * v[1]) / (nu * nv))
                    .clamp(-1., 1.)
                    .acos(),
            );
        }
        out
    };
    let mut guard = 0;
    while idx.len() > 3 && guard < 10 * n {
        guard += 1;
        let m = idx.len();
        let at = |k: usize| idx[(k + m) % m];
        let reflex: Vec<usize> = (0..m)
            .filter(|&k| cross(p[at(k + m - 1)], p[at(k)], p[at(k + 1)]) > 1e-14)
            .map(at)
            .collect();
        let mut best = None;
        let mut best_q = -1.;
        for k in 0..m {
            let (i0, i1, i2) = (at(k + m - 1), at(k), at(k + 1));
            let (a, b, c) = (p[i0], p[i1], p[i2]);
            if cross(a, b, c) >= -1e-14 {
                continue; // not convex in a clockwise polygon
            }
            let inside = reflex.iter().any(|&j| {
                if j == i0 || j == i1 || j == i2 {
                    return false;
                }
                let q = p[j];
                cross(a, b, q) < 0. && cross(b, c, q) < 0. && cross(c, a, q) < 0.
            });
            if inside {
                continue;
            }
            let q = min_angle(a, b, c);
            if q > best_q {
                best = Some(k);
                best_q = q;
            }
        }
        let k = best.unwrap_or(0);
        tris.push([at(k + m - 1), at(k), at(k + 1)]);
        idx.remove(k);
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_give_even_clockwise_rings_from_the_bottom() {
        for kind in [
            ProfileKind::FlatOval,
            ProfileKind::Rectangle,
            ProfileKind::Twin,
            ProfileKind::Ribbon,
        ] {
            let p = Profile::new(kind, 32, 3., 0.3, 3, 0., None).unwrap();
            let c = p.contour(0.);
            assert_eq!(c.len(), p.count, "{kind:?}");
            assert_eq!(c.len() % 2, 0);
            assert!(area(&c) < 0., "{kind:?} runs clockwise");
            assert!(c[0][1] < 0., "{kind:?} starts at the bottom");
            assert!(simple(&c), "{kind:?}");
            assert_eq!(p.cap(0.).len(), c.len() - 2, "{kind:?}");
        }
    }

    #[test]
    fn an_inset_stays_inside() {
        let p = Profile::new(ProfileKind::Rectangle, 32, 3., 0.3, 3, 0., None).unwrap();
        let outer = area(&p.contour(0.)).abs();
        let inner = area(&p.contour(0.2)).abs();
        assert!(inner < outer);
    }

    #[test]
    fn a_custom_triangle_works_and_a_bowtie_is_refused() {
        let tri = [[0., -1.], [1., 1.], [-1., 1.]];
        let p = Profile::new(ProfileKind::Custom, 12, 3., 0.3, 1, 0., Some(&tri)).unwrap();
        assert_eq!(p.contour(0.).len(), 12);
        let bow = [[-1., -1.], [1., 1.], [1., -1.], [-1., 1.]];
        assert!(Profile::new(ProfileKind::Custom, 12, 3., 0.3, 1, 0., Some(&bow)).is_err());
    }

    #[test]
    fn subdivided_rings_are_wider_control_points() {
        let p = Profile::new(ProfileKind::FlatOval, 16, 2., 0.3, 1, 0., None).unwrap();
        let f = p.contour(0.);
        let s = p.ring(0., OutputKind::CatmullClark);
        let reach = |q: &[P2]| q.iter().map(|q| len2(*q)).fold(0., f64::max);
        assert!(reach(&s) > reach(&f));
    }
}
