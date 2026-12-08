//! Cable ties stamped onto bundles (Cable Geometry).
//!
//! Ported from qkCableKit `libs/qkcable/geo/bundle.py` and `tie_data.py`
//! (MIT, Copyright (c) 2026 Leonard Billeke; notice in
//! `docs/licenses/qkcablekit/LICENSE`). The built-in zip tie mesh
//! (`cable_tie_points.bin`, `cable_tie_polys.bin`) is the kit's own model;
//! five of its n-gons repeat a corner (four keyholes round the buckle's
//! holes, one rectangle walked twice), which Operandi's meshes don't
//! allow, so those are stored as triangles of the same area (four) and as
//! their plain quad (one). Points, open boundary and cut stations are
//! unchanged.
//!
//! Two kinds of template:
//! - a user's tie (face polygons with the part `qk_tie`, modelled round the
//!   origin with the cable along +Z) is scaled to the bundle and copied;
//! - the built-in flat tie is installed round each bundle's real outline:
//!   the strap follows the convex hull of the packed cables, leaves it
//!   where a bend ends exactly in the buckle's channel and runs through
//!   the head. A Tie Tail above the head is cut off at a clean station and
//!   capped; a strap too short grows tooth by tooth (Tie Auto Length).
//!   Cut, growth and scale are decided on the guide's thickest radius, so
//!   a tie's polygon count never depends on the pose.
use crate::cable_bundle::TieInstance;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;
use std::sync::LazyLock;

/// Strap bend into the buckle: mid radius over thickness.
const BEND_R: f64 = 1.;

/// The flat tie's layout, in the template's own coordinates: strap along
/// −X, the head beyond `head_x0`, inner face at `y0`, width along Z.
#[derive(Clone, Debug)]
pub struct Wrap {
    pub y0: f64,
    pub thick: f64,
    pub head_x0: f64,
    pub head_len: f64,
    pub hole_u: f64,
    /// Strap lengths where it can be cut cleanly.
    pub stations: Vec<f64>,
    /// The repeatable tooth module [a, b) of the strap.
    pub module: Option<(f64, f64)>,
}

/// A tie template.
#[derive(Clone, Debug)]
pub struct Template {
    pub points: Vec<DVec3>,
    pub polys: Vec<Vec<usize>>,
    pub material: String,
    pub wrap: Option<Wrap>,
}

/// The built-in zip tie.
pub fn builtin() -> &'static Template {
    static TIE: LazyLock<Template> = LazyLock::new(|| {
        let raw = include_bytes!("cable_tie_points.bin");
        let points = raw
            .as_chunks::<12>()
            .0
            .iter()
            .map(|c| {
                let f =
                    |i: usize| f64::from(f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]));
                DVec3::new(f(0), f(4), f(8))
            })
            .collect();
        let raw = include_bytes!("cable_tie_polys.bin");
        let words: Vec<usize> = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c) as usize)
            .collect();
        let mut polys = Vec::new();
        let mut i = 0;
        while i < words.len() {
            let n = words[i];
            polys.push(words[i + 1..i + 1 + n].to_vec());
            i += 1 + n;
        }
        let stations = STATIONS.to_vec();
        Template {
            points,
            polys,
            material: "ZipTie".into(),
            wrap: Some(Wrap {
                y0: 0.,
                thick: 0.0015,
                head_x0: -0.0033765624999999994,
                head_len: 0.006126562499999999,
                hole_u: 0.0023765624999999976,
                stations,
                module: Some((0.11117343941926956, 0.11217343399524689)),
            }),
        }
    });
    &TIE
}

/// Where the built-in strap can be cut cleanly (its tooth seams).
#[allow(clippy::excessive_precision)]
const STATIONS: [f64; 115] = [
    0.0001734375230968005,
    0.0011734376870095736,
    0.0021734373852610595,
    0.0031734375491738326,
    0.004173437713086606,
    0.005173437876999379,
    0.006173437109589577,
    0.0071734372735023505,
    0.008173437437415124,
    0.009173437601327897,
    0.01017343776524067,
    0.011173437929153443,
    0.012173437161743642,
    0.01317343825697899,
    0.014173438420891762,
    0.015173436722159386,
    0.01617343688607216,
    0.017173437049984933,
    0.018173437213897706,
    0.01917343737781048,
    0.020173437541723252,
    0.021173437705636025,
    0.022173437869548798,
    0.02317343803346157,
    0.024173438197374345,
    0.025173438361287118,
    0.02617343666255474,
    0.027173436826467515,
    0.028173438853025437,
    0.02917343715429306,
    0.030173439180850983,
    0.031173437482118607,
    0.03217343578338623,
    0.033173437809944153,
    0.03417343611121178,
    0.0351734381377697,
    0.036173436439037324,
    0.037173438465595246,
    0.03817343676686287,
    0.03917343879342079,
    0.040173437094688416,
    0.04117343912124634,
    0.04217343742251396,
    0.043173435723781586,
    0.04417343775033951,
    0.04517343605160713,
    0.046173438078165055,
    0.04717343637943268,
    0.0481734384059906,
    0.049173436707258225,
    0.05017343873381615,
    0.05117343703508377,
    0.052173439061641694,
    0.05317343736290932,
    0.05417343566417694,
    0.055173437690734864,
    0.05617343599200249,
    0.05717343801856041,
    0.058173436319828034,
    0.059173438346385956,
    0.06017344037294388,
    0.061173434948921204,
    0.06217343697547913,
    0.06317343900203705,
    0.06417344102859497,
    0.0651734356045723,
    0.06617343763113022,
    0.06717343965768814,
    0.06817343423366547,
    0.06917343626022339,
    0.07017343828678131,
    0.07117344031333923,
    0.07217343488931656,
    0.07317343691587448,
    0.0741734389424324,
    0.07517344096899033,
    0.07617343554496765,
    0.07717343757152557,
    0.0781734395980835,
    0.07917343417406082,
    0.08017343620061874,
    0.08117343822717667,
    0.08217344025373459,
    0.08317343482971191,
    0.08417343685626984,
    0.08517343888282776,
    0.08617344090938568,
    0.08717343548536301,
    0.08817343751192093,
    0.08917343953847885,
    0.09017343411445618,
    0.0911734361410141,
    0.09217343816757202,
    0.09317344019412994,
    0.09417343477010727,
    0.09517343679666519,
    0.09617343882322311,
    0.09717344084978104,
    0.09817343542575836,
    0.09917343745231628,
    0.10017343947887421,
    0.10117343405485153,
    0.10217343608140945,
    0.10317343810796738,
    0.1041734401345253,
    0.10517343471050263,
    0.10617343673706055,
    0.10717343876361847,
    0.10817344079017639,
    0.10917343536615372,
    0.11017343739271164,
    0.11117343941926956,
    0.11217343399524689,
    0.11317343602180481,
    0.12457343528270721,
];

#[derive(Clone, Debug)]
enum HullPiece {
    Arc {
        c: DVec2,
        r: f64,
        a0: f64,
        u0: f64,
        u1: f64,
    },
    Seg {
        p0: DVec2,
        t: DVec2,
        n: DVec2,
        u0: f64,
        u1: f64,
    },
}

/// A closed convex path round circles of radius `r`: the shape of a taut
/// tie, arcs on the outer cables and tangents between them. u = 0 lies
/// where the outward normal points along +x (the head's anchor).
#[derive(Clone, Debug)]
pub struct Hull {
    pieces: Vec<HullPiece>,
    pub length: f64,
}

fn cross2(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

pub fn hull_path(centers: &[DVec2], r: f64) -> Hull {
    let mut c: Vec<DVec2> = Vec::new();
    for &p in centers {
        if !c.iter().any(|k| (p - *k).length() < 1e-12) {
            c.push(p);
        }
    }
    if c.len() <= 1 {
        let c0 = c.first().copied().unwrap_or_default();
        return Hull {
            pieces: vec![HullPiece::Arc {
                c: c0,
                r,
                a0: 0.,
                u0: 0.,
                u1: TAU * r,
            }],
            length: TAU * r,
        };
    }
    // Gift wrapping (n ≤ 37).
    let start = (0..c.len())
        .min_by(|&a, &b| c[a].x.total_cmp(&c[b].x).then(c[a].y.total_cmp(&c[b].y)))
        .unwrap_or(0);
    let mut hull = vec![start];
    loop {
        let p = c[hull[hull.len() - 1]];
        let mut cand: Option<usize> = None;
        for j in 0..c.len() {
            if j == hull[hull.len() - 1] {
                continue;
            }
            let Some(k) = cand else {
                cand = Some(j);
                continue;
            };
            let cr = cross2(c[k] - p, c[j] - p);
            if cr < -1e-15 || (cr.abs() <= 1e-15 && (c[j] - p).length() > (c[k] - p).length()) {
                cand = Some(j);
            }
        }
        let Some(k) = cand else { break };
        if k == start {
            break;
        }
        hull.push(k);
        if hull.len() > c.len() {
            break;
        }
    }
    let v: Vec<DVec2> = hull.iter().map(|&i| c[i]).collect();
    let m = v.len();
    let mut a = Vec::with_capacity(m);
    let mut seg_len = Vec::with_capacity(m);
    let mut seg_t = Vec::with_capacity(m);
    let mut seg_n = Vec::with_capacity(m);
    for j in 0..m {
        let e = v[(j + 1) % m] - v[j];
        let ln = e.length();
        let t = e / ln.max(1e-300);
        let n = DVec2::new(t.y, -t.x);
        a.push(n.y.atan2(n.x));
        seg_len.push(ln);
        seg_t.push(t);
        seg_n.push(n);
    }
    let ext: Vec<f64> = (0..m)
        .map(|j| (a[(j + 1) % m] - a[j]).rem_euclid(TAU))
        .collect();
    let (mut k, mut c_off) = (0, 0.);
    for j in 0..m {
        let t = (0. - a[j]).rem_euclid(TAU);
        if t <= ext[j] + 1e-12 {
            k = j;
            c_off = t.min(ext[j]);
            break;
        }
    }
    let mut pieces = Vec::new();
    let mut u = 0.;
    let add_arc = |pieces: &mut Vec<HullPiece>, u: &mut f64, center: DVec2, a0: f64, span: f64| {
        if span <= 1e-12 {
            return;
        }
        pieces.push(HullPiece::Arc {
            c: center,
            r,
            a0,
            u0: *u,
            u1: *u + r * span,
        });
        *u += r * span;
    };
    let add_seg = |pieces: &mut Vec<HullPiece>, u: &mut f64, j: usize| {
        if seg_len[j] <= 1e-12 {
            return;
        }
        pieces.push(HullPiece::Seg {
            p0: v[j] + r * seg_n[j],
            t: seg_t[j],
            n: seg_n[j],
            u0: *u,
            u1: *u + seg_len[j],
        });
        *u += seg_len[j];
    };
    add_arc(&mut pieces, &mut u, v[(k + 1) % m], 0., ext[k] - c_off);
    for step in 1..m {
        let j = (k + step) % m;
        add_seg(&mut pieces, &mut u, j);
        add_arc(&mut pieces, &mut u, v[(j + 1) % m], a[j], ext[j]);
    }
    add_seg(&mut pieces, &mut u, k);
    add_arc(&mut pieces, &mut u, v[(k + 1) % m], a[k], c_off);
    Hull { pieces, length: u }
}

/// Position and outward normal of the hull at arc position `u`.
pub fn hull_eval(h: &Hull, u: f64) -> (DVec2, DVec2) {
    let u = u.clamp(0., h.length);
    let mut out = (DVec2::ZERO, DVec2::ZERO);
    for p in &h.pieces {
        match *p {
            HullPiece::Seg { p0, t, n, u0, u1 } => {
                if u >= u0 - 1e-9 && u <= u1 + 1e-9 {
                    out = (p0 + (u - u0) * t, n);
                }
            }
            HullPiece::Arc { c, r, a0, u0, u1 } => {
                if u >= u0 - 1e-9 && u <= u1 + 1e-9 {
                    let a = a0 + (u - u0) / r;
                    let n = DVec2::new(a.cos(), a.sin());
                    out = (c + r * n, n);
                }
            }
        }
    }
    out
}

/// Where the strap leaves the hull and its bend into the buckle.
struct Zones {
    p0: DVec2,
    n0: DVec2,
    t0: DVec2,
    s_h: f64,
    mids: Vec<DVec2>,
    ms: Vec<DVec2>,
    cum: Vec<f64>,
    e: DVec2,
    e_h: f64,
    s_need: f64,
    thick: f64,
}

fn interp_vec(xp: &[f64], fp: &[DVec2], x: f64) -> DVec2 {
    let (i, f) = crate::cable_frames::interp_index(xp, x);
    if fp.len() < 2 {
        return fp.first().copied().unwrap_or_default();
    }
    fp[i] + (fp[i + 1] - fp[i]) * f
}

/// The channel line is fixed in head coordinates: mid-line at tangent
/// offset −hole_u from the seam, along the head axis n0. The strap leaves
/// the hull at s_h and bends on a circle of radius r_b until it runs along
/// n0 on that line; s_h comes from bisection. No root: the channel lies
/// beyond the bundle's side, and a smooth S-curve takes the strap there.
fn exit_plan(
    h: &Hull,
    p0: DVec2,
    n0: DVec2,
    t0: DVec2,
    hole_u: f64,
    thick: f64,
    r_b: f64,
) -> (f64, Vec<DVec2>, Vec<DVec2>, Vec<f64>) {
    const K: usize = 49;
    let l = h.length;
    let us: Vec<f64> = (0..1025)
        .map(|i| 0.25 * l + 0.75 * l * i as f64 / 1024.)
        .collect();
    let ev: Vec<(DVec2, DVec2)> = us.iter().map(|&u| hull_eval(h, u)).collect();
    let i_lo = ev.iter().rposition(|(_, n)| n.dot(n0) <= 1e-9).unwrap_or(0);
    let s_lo = us[i_lo];
    let t_c = |pq: DVec2, nq: DVec2| {
        let a2 = pq + 0.5 * thick * nq;
        (a2 - p0).dot(t0) + r_b * (1. + nq.dot(t0))
    };
    let target = -hole_u;
    let tc: Vec<f64> = ev[i_lo..].iter().map(|&(p, n)| t_c(p, n)).collect();
    if tc[0] <= target {
        let j = i_lo + tc.partition_point(|&v| v <= target);
        let j = j.clamp(i_lo + 1, us.len() - 1);
        let fine: Vec<f64> = (0..257)
            .map(|i| us[j - 1] + (us[j] - us[j - 1]) * i as f64 / 256.)
            .collect();
        let ft: Vec<f64> = fine
            .iter()
            .map(|&u| {
                let (p, n) = hull_eval(h, u);
                t_c(p, n)
            })
            .collect();
        let k = ft.partition_point(|&v| v <= target).clamp(1, 256);
        let (a, b) = (ft[k - 1], ft[k]);
        let w = if b <= a {
            0.
        } else {
            ((target - a) / (b - a)).clamp(0., 1.)
        };
        let s_h = fine[k - 1] + w * (fine[k] - fine[k - 1]);
        let (ph, nh) = hull_eval(h, s_h);
        let c = ph + (0.5 * thick + r_b) * nh;
        let a_n = nh.y.atan2(nh.x);
        let a_e = (-t0.y).atan2(-t0.x);
        let mut beta = (a_n - a_e).rem_euclid(TAU);
        if beta > std::f64::consts::PI {
            beta = 0.;
        }
        let phi: Vec<f64> = (0..K).map(|i| beta * i as f64 / (K - 1) as f64).collect();
        let ms: Vec<DVec2> = phi
            .iter()
            .map(|&p| DVec2::new((a_n - p).cos(), (a_n - p).sin()))
            .collect();
        let mids = ms.iter().map(|&m| c - r_b * m).collect();
        let cum = phi.iter().map(|p| r_b * p).collect();
        return (s_h, mids, ms, cum);
    }
    let (ps, ns) = ev[i_lo];
    let a2 = ps + 0.5 * thick * ns;
    let ta = DVec2::new(-ns.y, ns.x);
    let lateral = ((a2 - p0).dot(t0) - target).abs();
    let h0 = (a2 - p0).dot(n0);
    let e = p0 + target * t0 + (h0 + (2.5 * lateral).max(r_b)) * n0;
    let w = (e - a2).length();
    let mids: Vec<DVec2> = (0..K)
        .map(|i| {
            let lam = i as f64 / (K - 1) as f64;
            let (l2, l3) = (lam * lam, lam * lam * lam);
            (2. * l3 - 3. * l2 + 1.) * a2
                + (l3 - 2. * l2 + lam) * w * ta
                + (-2. * l3 + 3. * l2) * e
                + (l3 - l2) * w * n0
        })
        .collect();
    let ms: Vec<DVec2> = (0..K)
        .map(|i| {
            let d = if i == 0 {
                mids[1] - mids[0]
            } else if i == K - 1 {
                mids[K - 1] - mids[K - 2]
            } else {
                (mids[i + 1] - mids[i - 1]) * 0.5
            };
            let t = d / d.length().max(1e-300);
            DVec2::new(t.y, -t.x)
        })
        .collect();
    let mut cum = vec![0.];
    for w in mids.windows(2) {
        cum.push(cum[cum.len() - 1] + (w[1] - w[0]).length());
    }
    (s_lo, mids, ms, cum)
}

fn head_top(points: &[DVec3], wrap: &Wrap) -> f64 {
    let top = points
        .iter()
        .filter(|p| p.x > wrap.head_x0)
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max);
    if top.is_finite() {
        top - wrap.y0
    } else {
        2. * wrap.thick
    }
}

fn tie_zones(h: &Hull, wrap: &Wrap, sc: f64, top: f64) -> Zones {
    let thick = wrap.thick * sc;
    let hole_u = if wrap.hole_u > 0. {
        wrap.hole_u
    } else {
        0.5 * wrap.head_len
    } * sc;
    let r_b = BEND_R * thick;
    let (p0, n0) = hull_eval(h, 0.);
    let t0 = DVec2::new(-n0.y, n0.x);
    let (s_h, mids, ms, cum) = exit_plan(h, p0, n0, t0, hole_u, thick, r_b);
    let e = mids[mids.len() - 1];
    let e_h = (e - p0).dot(n0);
    let s_need = s_h + cum[cum.len() - 1] + (top * sc - e_h).max(0.);
    Zones {
        p0,
        n0,
        t0,
        s_h,
        mids,
        ms,
        cum,
        e,
        e_h,
        s_need,
        thick,
    }
}

/// The smallest scale ≥ `sc0` at which the strap reaches through the head
/// with about 8% of it left as tail.
fn auto_scale(h: &Hull, wrap: &Wrap, sc0: f64, avail: f64, top: f64) -> f64 {
    let mut sc = sc0;
    for _ in 0..30 {
        let z = tie_zones(h, wrap, sc, top);
        let need = z.s_need + 0.08 * avail * sc;
        if avail * sc >= need {
            break;
        }
        sc *= (need / (avail * sc).max(1e-12)).max(1.02);
    }
    sc
}

/// Scaled template points → installed positions. `tail_len` squeezes the
/// part above the head top into that length (when the strap can't be cut).
fn apply_zones(
    p: &[DVec3],
    h: &Hull,
    wrap: &Wrap,
    z: &Zones,
    sc: f64,
    tail_len: Option<f64>,
) -> Vec<DVec3> {
    let y0 = wrap.y0 * sc;
    let hx0 = wrap.head_x0 * sc;
    let len_b = z.cum[z.cum.len() - 1];
    let lam_max = p
        .iter()
        .filter(|q| q.x <= hx0 && hx0 - q.x > z.s_h + len_b)
        .map(|q| hx0 - q.x - z.s_h - len_b)
        .fold(0., f64::max);
    p.iter()
        .map(|q| {
            let s = hx0 - q.x;
            let vh = q.y - y0;
            let dv = vh - 0.5 * z.thick;
            let xy = if q.x > hx0 {
                z.p0 + vh * z.n0 - (q.x - hx0) * z.t0
            } else if s <= z.s_h {
                let (pa, na) = hull_eval(h, s);
                pa + vh * na
            } else if s <= z.s_h + len_b && len_b > 1e-12 {
                let qq = s - z.s_h;
                let mid = interp_vec(&z.cum, &z.mids, qq);
                let m = interp_vec(&z.cum, &z.ms, qq).normalize_or_zero();
                mid + dv * m
            } else {
                let mut lam = s - z.s_h - len_b;
                if let Some(t) = tail_len
                    && lam_max > t
                    && t > 0.
                {
                    lam *= t / lam_max;
                }
                z.e + lam * z.n0 - dv * z.t0
            };
            DVec3::new(xy.x, xy.y, q.z)
        })
        .collect()
}

/// The built-in strap made longer by `n_extra` copies of its tooth module,
/// welded station to station; the tip moves on by n_extra periods.
/// Returns (points, polygons); the template itself when the module doesn't
/// repeat cleanly.
fn grow_strap(
    t: &[DVec3],
    tp: &[Vec<usize>],
    wrap: &Wrap,
    n_extra: usize,
) -> (Vec<DVec3>, Vec<Vec<usize>>) {
    let Some((a, b)) = wrap.module else {
        return (t.to_vec(), tp.to_vec());
    };
    if n_extra == 0 {
        return (t.to_vec(), tp.to_vec());
    }
    let per = b - a;
    let hx0 = wrap.head_x0;
    let s: Vec<f64> = t.iter().map(|p| hx0 - p.x).collect();
    let tol = 1e-5;
    let in_end: Vec<bool> = tp
        .iter()
        .map(|pv| pv.iter().all(|&v| (s[v] - b).abs() < tol))
        .collect();
    let smin = |pv: &Vec<usize>| pv.iter().map(|&v| s[v]).fold(f64::INFINITY, f64::min);
    let smax = |pv: &Vec<usize>| pv.iter().map(|&v| s[v]).fold(f64::NEG_INFINITY, f64::max);
    let module: Vec<usize> = (0..tp.len())
        .filter(|&i| smin(&tp[i]) >= a - tol && smax(&tp[i]) <= b + tol && !in_end[i])
        .collect();
    let mv: BTreeSet<usize> = module.iter().flat_map(|&i| tp[i].iter().copied()).collect();
    let start: Vec<usize> = mv
        .iter()
        .copied()
        .filter(|&v| (s[v] - a).abs() < tol)
        .collect();
    let end: Vec<usize> = mv
        .iter()
        .copied()
        .filter(|&v| (s[v] - b).abs() < tol)
        .collect();
    if module.is_empty() || start.is_empty() || start.len() != end.len() {
        return (t.to_vec(), tp.to_vec());
    }
    let edge: BTreeSet<usize> = start.iter().chain(&end).copied().collect();
    let inner: Vec<usize> = mv.iter().copied().filter(|v| !edge.contains(v)).collect();
    let mut matched: HashMap<usize, usize> = HashMap::new();
    for &v in &start {
        let (k, d) = end
            .iter()
            .map(|&e| {
                (
                    e,
                    (DVec2::new(t[e].y, t[e].z) - DVec2::new(t[v].y, t[v].z)).length(),
                )
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap_or((0, f64::INFINITY));
        if d > 1e-6 {
            return (t.to_vec(), tp.to_vec());
        }
        matched.insert(v, k);
    }
    if matched.values().collect::<BTreeSet<_>>().len() != end.len() {
        return (t.to_vec(), tp.to_vec());
    }
    let end_set: BTreeSet<usize> = end.iter().copied().collect();
    let mut out = t.to_vec();
    for (i, p) in out.iter_mut().enumerate() {
        let past = s[i] > b + tol || ((s[i] - b).abs() < tol && !end_set.contains(&i));
        if past {
            p.x -= n_extra as f64 * per;
        }
    }
    let mut new_pts = Vec::new();
    let mut nxt = t.len();
    let mut cur: HashMap<usize, usize> = end.iter().map(|&e| (e, e)).collect();
    let mut added = Vec::new();
    for j in 1..=n_extra {
        let shift = DVec3::new(j as f64 * per, 0., 0.);
        let mut new_end = HashMap::new();
        let mut new_in = HashMap::new();
        for &e in &end {
            new_end.insert(e, nxt);
            new_pts.push(t[e] - shift);
            nxt += 1;
        }
        for &v in &inner {
            new_in.insert(v, nxt);
            new_pts.push(t[v] - shift);
            nxt += 1;
        }
        for &i in &module {
            added.push(
                tp[i]
                    .iter()
                    .map(|v| {
                        if let Some(m) = matched.get(v) {
                            cur[m]
                        } else if let Some(&e) = new_end.get(v) {
                            e
                        } else {
                            new_in[v]
                        }
                    })
                    .collect::<Vec<_>>(),
            );
        }
        cur = new_end;
    }
    let mut polys: Vec<Vec<usize>> = tp
        .iter()
        .enumerate()
        .map(|(i, pv)| {
            if smax(pv) > b + tol || in_end[i] {
                pv.iter()
                    .map(|v| if end_set.contains(v) { cur[v] } else { *v })
                    .collect()
            } else {
                pv.clone()
            }
        })
        .collect();
    out.extend(new_pts);
    polys.extend(added);
    (out, polys)
}

/// The polygons kept when the strap is cut at `station`, the points they
/// use, and the cap loops closing the cut.
fn cut_plan(
    polys: &[Vec<usize>],
    smax: &[f64],
    s: &[f64],
    station: f64,
) -> (Vec<usize>, Vec<usize>, Vec<Vec<usize>>) {
    let eps = 1e-6;
    let kept: Vec<usize> = (0..polys.len())
        .filter(|&i| smax[i] <= station + eps)
        .collect();
    let mut count: HashMap<(usize, usize), usize> = HashMap::new();
    let edges = |pv: &Vec<usize>| {
        (0..pv.len())
            .map(|k| (pv[k], pv[(k + 1) % pv.len()]))
            .collect::<Vec<_>>()
    };
    for &i in &kept {
        for (a, b) in edges(&polys[i]) {
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    // Walked in first-seen order, so the caps start where the kit's do.
    let mut nxt: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut order = Vec::new();
    for &i in &kept {
        for (a, b) in edges(&polys[i]) {
            if count[&(a.min(b), a.max(b))] == 1
                && (s[a] - station).abs() < 1e-6
                && (s[b] - station).abs() < 1e-6
            {
                nxt.entry(b)
                    .or_insert_with(|| {
                        order.push(b);
                        Vec::new()
                    })
                    .push(a);
            }
        }
    }
    let mut caps = Vec::new();
    if !nxt.is_empty() && nxt.values().all(|v| v.len() == 1) {
        let mut seen = BTreeSet::new();
        for st in order {
            if seen.contains(&st) {
                continue;
            }
            let mut lp = Vec::new();
            let mut cur = st;
            while !seen.contains(&cur) && nxt.contains_key(&cur) {
                seen.insert(cur);
                lp.push(cur);
                cur = nxt[&cur][0];
            }
            if cur == st && lp.len() >= 3 {
                caps.push(lp);
            }
        }
    }
    let used: Vec<usize> = kept
        .iter()
        .flat_map(|&i| polys[i].iter().copied())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    (kept, used, caps)
}

/// Points used, body polygons and caps of a cut strap.
type CutPlan = (Vec<usize>, Vec<Vec<usize>>, Vec<Vec<usize>>);

/// A guide's pack for [`stamp_wrap`].
pub struct PackRef {
    pub offsets: Vec<(f64, f64)>,
    pub r_max: f64,
}

/// What stamping added.
#[derive(Default)]
pub struct Stamped {
    pub points: Vec<DVec3>,
    pub polys: Vec<Vec<u32>>,
    /// Ties whose strap doesn't reach round.
    pub short: usize,
    /// Ties grown or scaled up.
    pub sized: usize,
}

/// Installs the flat tie round each instance's own bundle section: the
/// hull of the pack circles at that tie's radius, turned by the
/// instance's extra rotation. `base` is the index of the first new point.
#[allow(clippy::too_many_arguments)]
pub fn stamp_wrap(
    base: u32,
    instances: &[TieInstance],
    refs: &[PackRef],
    tpl: &Template,
    wrap: &Wrap,
    tie_scale: f64,
    tail: f64,
    auto_size: bool,
) -> Stamped {
    let t = &tpl.points;
    let hx0 = wrap.head_x0;
    let avail = t.iter().map(|p| hx0 - p.x).fold(f64::MIN, f64::max);
    let top = head_top(t, wrap);
    let stations = &wrap.stations;
    let (grow, m_b, m_p) = match wrap.module {
        Some((a, b)) if auto_size && b - a > 1e-9 => (true, b, b - a),
        _ => (false, 0., 0.),
    };
    struct Strap {
        pts: Vec<DVec3>,
        polys: Vec<Vec<usize>>,
        s: Vec<f64>,
        smax: Vec<f64>,
    }
    let mut straps: BTreeMap<usize, Strap> = BTreeMap::new();
    let mut plans: BTreeMap<(usize, Option<i64>), CutPlan> = BTreeMap::new();
    let sc0 = tie_scale.max(1e-9);
    let mut out = Stamped::default();
    let mut next = base;
    for inst in instances {
        let Some(r) = refs.get(inst.guide) else {
            continue;
        };
        let centers: Vec<DVec2> = r
            .offsets
            .iter()
            .map(|&(rho, phi)| {
                DVec2::new(
                    rho * (phi - inst.extra).cos(),
                    rho * (phi - inst.extra).sin(),
                )
            })
            .collect();
        let r_loc = inst.radius.max(1e-9);
        let r_ref = r.r_max.max(r_loc);
        let ref_path = hull_path(&centers, r_ref);
        let path = if r_ref != r_loc {
            hull_path(&centers, r_loc)
        } else {
            ref_path.clone()
        };
        let sc = if auto_size && !grow {
            auto_scale(&ref_path, wrap, sc0, avail, top)
        } else {
            sc0
        };
        let z = tie_zones(&path, wrap, sc, top);
        let z_ref = tie_zones(&ref_path, wrap, sc, top);
        let (mut n_extra, mut station) = (0usize, None);
        if tail > 0. {
            let need = (z_ref.s_need + tail * sc) / sc + 3e-4;
            if grow && need > m_b + 1e-9 {
                n_extra = ((need - m_b) / m_p - 1e-9).ceil() as usize;
                station = Some(m_b + n_extra as f64 * m_p);
            } else if !stations.is_empty() {
                station = stations.iter().copied().find(|&st| st >= need);
            }
        } else if grow {
            let need = z_ref.s_need / sc + 0.08 * avail;
            if need > avail + 1e-9 {
                n_extra = ((need - avail) / m_p - 1e-9).ceil() as usize;
            }
        }
        if n_extra > 0 || sc > sc0 * (1. + 1e-9) {
            out.sized += 1;
        }
        let strap = straps.entry(n_extra).or_insert_with(|| {
            let (pts, polys) = grow_strap(t, &tpl.polys, wrap, n_extra);
            let s: Vec<f64> = pts.iter().map(|p| hx0 - p.x).collect();
            let smax = polys
                .iter()
                .map(|pv| pv.iter().map(|&v| s[v]).fold(f64::NEG_INFINITY, f64::max))
                .collect();
            Strap {
                pts,
                polys,
                s,
                smax,
            }
        });
        let reach = station.unwrap_or_else(|| strap.s.iter().copied().fold(f64::MIN, f64::max));
        if reach * sc < z.s_need - 1e-12 {
            out.short += 1;
        }
        let tail_len = if station.is_none() && tail > 0. {
            Some((top * sc - z.e_h).max(0.) + tail * sc)
        } else {
            None
        };
        let key = (n_extra, station.map(|s| (s * 1e9).round() as i64));
        let plan = plans.entry(key).or_insert_with(|| match station {
            None => (
                (0..strap.pts.len()).collect(),
                strap.polys.clone(),
                Vec::new(),
            ),
            Some(st) => {
                let (kept, used, caps) = cut_plan(&strap.polys, &strap.smax, &strap.s, st);
                let remap: HashMap<usize, usize> =
                    used.iter().enumerate().map(|(k, &v)| (v, k)).collect();
                let body = kept
                    .iter()
                    .map(|&i| strap.polys[i].iter().map(|v| remap[v]).collect())
                    .collect();
                let caps = caps
                    .iter()
                    .map(|c| c.iter().map(|v| remap[v]).collect())
                    .collect();
                (used, body, caps)
            }
        });
        let (used, body, caps) = &*plan;
        let scaled: Vec<DVec3> = used.iter().map(|&i| strap.pts[i] * sc).collect();
        let local = apply_zones(&scaled, &path, wrap, &z, sc, tail_len);
        out.points
            .extend(local.iter().map(|p| inst.pos + inst.m * *p));
        for pv in body.iter().chain(caps) {
            out.polys
                .push(pv.iter().map(|&i| next + i as u32).collect());
        }
        next += used.len() as u32;
    }
    out
}

/// One copy of a user's template per instance, scaled by `scales`.
pub fn stamp(base: u32, instances: &[TieInstance], scales: &[f64], tpl: &Template) -> Stamped {
    let mut out = Stamped::default();
    let mut next = base;
    for (inst, &scale) in instances.iter().zip(scales) {
        out.points
            .extend(tpl.points.iter().map(|p| inst.pos + inst.m * (*p * scale)));
        for pv in &tpl.polys {
            out.polys
                .push(pv.iter().map(|&i| next + i as u32).collect());
        }
        next += tpl.points.len() as u32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DMat3;

    #[test]
    fn the_builtin_tie_loads() {
        let t = builtin();
        assert_eq!(t.points.len(), 3028);
        assert_eq!(t.polys.len(), 2979);
        assert!(
            t.polys
                .iter()
                .all(|p| p.iter().collect::<BTreeSet<_>>().len() == p.len())
        );
        assert!(t.polys.iter().flatten().all(|&i| i < t.points.len()));
    }

    #[test]
    fn a_hull_round_one_circle_is_the_circle() {
        let h = hull_path(&[DVec2::ZERO], 0.01);
        assert!((h.length - TAU * 0.01).abs() < 1e-12);
        let (p, n) = hull_eval(&h, 0.);
        assert!((p - DVec2::new(0.01, 0.)).length() < 1e-12);
        assert!((n - DVec2::X).length() < 1e-12);
    }

    #[test]
    fn a_hull_round_three_circles_is_convex_and_longer() {
        let c = [
            DVec2::new(0.01, 0.),
            DVec2::new(-0.005, 0.0087),
            DVec2::new(-0.005, -0.0087),
        ];
        let h = hull_path(&c, 0.005);
        assert!(h.length > TAU * 0.005);
        let (_, n) = hull_eval(&h, 0.);
        assert!(
            (n - DVec2::X).length() < 1e-9,
            "the seam's normal points along +x"
        );
    }

    #[test]
    fn a_wrapped_tie_closes_round_a_bundle() {
        let tpl = builtin();
        let wrap = tpl.wrap.clone().unwrap();
        let inst = TieInstance {
            pos: DVec3::ZERO,
            m: DMat3::IDENTITY,
            guide: 0,
            radius: 0.002,
            extra: 0.,
        };
        let refs = [PackRef {
            offsets: vec![(0.0042, 0.), (0.0042, TAU / 3.), (0.0042, 2. * TAU / 3.)],
            r_max: 0.002,
        }];
        let s = stamp_wrap(0, &[inst], &refs, tpl, &wrap, 1., 0.02, true);
        assert_eq!(s.short, 0);
        assert!(!s.polys.is_empty());
        assert!(
            s.polys
                .iter()
                .flatten()
                .all(|&i| (i as usize) < s.points.len())
        );
        // Installed round the bundle: nothing far from it.
        let far = s
            .points
            .iter()
            .map(|p| DVec2::new(p.x, p.y).length())
            .fold(0., f64::max);
        assert!(far < 0.05, "{far}");
    }
}
