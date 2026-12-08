//! Cable bundles (looms) and where their ties go (Cable Geometry).
//!
//! Ported from qkCableKit `libs/qkcable/geo/bundle.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! Bundle mode (Bundle Count ≥ 1): every input path is a guide. It is
//! refined once here (the cables carry Subdivide 1), its frame comes from
//! `cable_normal` when present, and Bundle Count cables of the guide's
//! radius are packed round it: up to six as a ring, seven and more as
//! hexagonal layers, each with 5% clearance. Bundle Twist turns the pack
//! round the guide like a lay. Every cable takes its radial direction as
//! its frame normal, so the seams stay put while the guide's frame does.
//! Short curves touching a guide's end become its leads: one packed cable
//! fans onto each, one continuous tube. Tie Bulge lets the pack breathe
//! between ties: the factor is 1 at every tie and 1 + bulge halfway.
use crate::cable_build::CablePath;
use crate::cable_frames::{
    Centerline, arc_length, double_reflection, path_frames, start_normal, tangents,
};
use crate::cable_sections::{refine, separate_duplicates};
use crate::cable_strands::Rng;
use crate::cable_topology::median_radius;
use glam::{DMat3, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

/// Packed cables keep 5% air between each other.
const SLOT_CLEAR: f64 = 1.05;
/// Ties per guide at most; more is a modelling accident.
pub const MAX_TIES: usize = 200;

fn smoothstep_fall(u: f64) -> f64 {
    let u = u.clamp(0., 1.);
    1. - u * u * (3. - 2. * u)
}

/// Per lead: (guide, guide end, lead end).
pub type Links = BTreeMap<usize, (usize, usize, usize)>;

/// Guides and leads: at every node of coinciding ends (tolerance widened
/// to `snap`) the longest path is the guide and every other path a lead
/// connecting with that end. Returns the guides and, per lead, (guide,
/// guide end, lead end).
pub fn classify(paths: &[CablePath], snap: f64) -> (Vec<usize>, Links) {
    let n = paths.len();
    let med: Vec<f64> = paths.iter().map(|p| median_radius(&p.radius)).collect();
    let length: Vec<f64> = paths
        .iter()
        .map(|p| arc_length(&p.points).last().copied().unwrap_or(0.))
        .collect();
    let ends: Vec<(usize, usize)> = (0..n)
        .filter(|&k| paths[k].points.len() >= 2)
        .flat_map(|k| [(k, 0), (k, 1)])
        .collect();
    let pos = |e: (usize, usize)| {
        let q = &paths[e.0].points;
        if e.1 == 0 { q[0] } else { q[q.len() - 1] }
    };
    let mut parent: BTreeMap<(usize, usize), (usize, usize)> =
        ends.iter().map(|&e| (e, e)).collect();
    fn find(
        p: &mut BTreeMap<(usize, usize), (usize, usize)>,
        mut e: (usize, usize),
    ) -> (usize, usize) {
        while p[&e] != e {
            let up = p[&p[&e]];
            p.insert(e, up);
            e = up;
        }
        e
    }
    for (i, &ei) in ends.iter().enumerate() {
        for &ej in &ends[i + 1..] {
            if ei.0 == ej.0 {
                continue;
            }
            let tol = (0.25 * med[ei.0].min(med[ej.0])).max(1e-6).max(snap);
            if (pos(ei) - pos(ej)).length() <= tol {
                let (a, b) = (find(&mut parent, ei), find(&mut parent, ej));
                parent.insert(a, b);
            }
        }
    }
    let mut groups: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for &e in &ends {
        let r = find(&mut parent, e);
        groups.entry(r).or_default().push(e);
    }
    let mut nodes: Vec<Vec<(usize, usize)>> = groups
        .into_values()
        .filter(|g| g.iter().map(|e| e.0).collect::<BTreeSet<_>>().len() >= 2)
        .map(|mut g| {
            g.sort();
            g
        })
        .collect();
    let longest = |g: &Vec<(usize, usize)>| g.iter().map(|e| length[e.0]).fold(0., f64::max);
    nodes.sort_by(|a, b| longest(b).total_cmp(&longest(a)));
    #[derive(PartialEq)]
    enum R {
        Guide,
        Lead,
    }
    let mut role: BTreeMap<usize, R> = BTreeMap::new();
    let mut connect = BTreeMap::new();
    for node in &nodes {
        let mut ks: Vec<usize> = node
            .iter()
            .map(|e| e.0)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        ks.sort_by(|a, b| length[*b].total_cmp(&length[*a]));
        let Some(guide) = ks.into_iter().find(|k| role.get(k) != Some(&R::Lead)) else {
            continue;
        };
        role.insert(guide, R::Guide);
        let gw = node.iter().find(|e| e.0 == guide).map_or(0, |e| e.1);
        for &(k, w) in node {
            if k == guide || role.get(&k) == Some(&R::Guide) || connect.contains_key(&k) {
                continue;
            }
            role.insert(k, R::Lead);
            connect.insert(k, (guide, gw, w));
        }
    }
    let guides = (0..n).filter(|k| role.get(k) != Some(&R::Lead)).collect();
    (guides, connect)
}

/// (rho, phi) per cable in multiples of the cable radius, plus the outer
/// radius factor. 1: the centre. 2–6: a ring. 7+: hexagonal layers, ring j
/// holding up to 6j cables, odd rings offset by half a slot.
pub fn pack(count: usize) -> (Vec<(f64, f64)>, f64) {
    let count = count.max(1);
    if count == 1 {
        return (vec![(0., 0.)], 1.);
    }
    if count <= 6 {
        let rho = SLOT_CLEAR / (PI / count as f64).sin();
        let out = (0..count)
            .map(|k| (rho, TAU * k as f64 / count as f64))
            .collect();
        return (out, rho + 1.);
    }
    let mut out = vec![(0., 0.)];
    let (mut left, mut j) = (count - 1, 0);
    while left > 0 {
        j += 1;
        let n_ring = (6 * j).min(left);
        let rho = 2. * j as f64 * SLOT_CLEAR;
        let phi0 = (j % 2) as f64 * PI / n_ring as f64;
        out.extend((0..n_ring).map(|k| (rho, phi0 + TAU * k as f64 / n_ring as f64)));
        left -= n_ring;
    }
    let outer = out.iter().map(|o| o.0).fold(0., f64::max) + 1.;
    (out, outer)
}

fn bulge_factor(arc: &[f64], spacing: f64, offset: f64, amount: f64) -> Vec<f64> {
    if amount <= 0. || spacing <= 0. {
        return vec![1.; arc.len()];
    }
    arc.iter()
        .map(|a| 1. + amount * (PI * (a - offset) / spacing).sin().powi(2))
        .collect()
}

struct Fine {
    points: Vec<DVec3>,
    radius: Vec<f64>,
    normals: Option<Vec<DVec3>>,
}

fn refine_path(path: &CablePath, subdivide: usize) -> Fine {
    let sub = path.subdivide.unwrap_or(subdivide).max(1);
    let mut f = refine(&path.points, &path.radius, path.normals.as_deref(), sub);
    separate_duplicates(&mut f.points, &f.radius);
    Fine {
        points: f.points,
        radius: f.radius,
        normals: f.normals,
    }
}

/// A lead offset by the pack vector, fading out over `fan` (smoothstep).
/// The connection is at index 0; the offset's direction is carried along
/// the lead by double reflection.
fn lead_blend(fine: &[DVec3], offset: DVec3, fan: f64) -> Vec<DVec3> {
    let tc = tangents(fine);
    let rho = offset.length();
    let start = offset - offset.dot(tc[0]) * tc[0];
    let norm = start.length();
    let start = if norm < (0.05 * rho).max(1e-9) {
        start_normal(tc[0], if rho > 1e-12 { offset } else { DVec3::Y }).0
    } else {
        start / norm
    };
    let rc = double_reflection(fine, &tc, start);
    let arc = arc_length(fine);
    fine.iter()
        .zip(&rc)
        .zip(&arc)
        .map(|((p, r), a)| *p + smoothstep_fall(a / fan.max(1e-9)) * rho * *r)
        .collect()
}

/// The first `fan` of the offset lead replaced by a Hermite curve from the
/// cable's true seam point leaving along `t_out` and landing on the lead
/// with its tangent. Same stations, same count.
fn bridge(lp: &[DVec3], seam: DVec3, t_out: DVec3, fan: f64) -> Vec<DVec3> {
    let arc = arc_length(lp);
    let total = arc[arc.len() - 1];
    if total <= 1e-12 {
        return lp.to_vec();
    }
    let mut fb = fan.max(1e-6).min(0.5 * total);
    let count = |fb: f64| arc.iter().filter(|&&a| a <= fb).count();
    let mut j = count(fb) as isize - 1;
    if j < 2 || j as usize + 1 >= lp.len() {
        return lp.to_vec();
    }
    let ta = t_out / t_out.length().max(1e-300);
    let tang = |j: usize| {
        let d = lp[j + 1] - lp[j - 1];
        d / d.length().max(1e-300)
    };
    let mut tb = tang(j as usize);
    if ta.dot(tb) < 0.2 {
        // The lead heads back against the departure: room for the hairpin.
        fb = (2.5 * fb).min(0.5 * total);
        j = count(fb) as isize - 1;
        if j as usize + 1 >= lp.len() {
            return lp.to_vec();
        }
        tb = tang(j as usize);
    }
    let j = j as usize;
    let (a, b) = (seam, lp[j]);
    let chord = (b - a).length().max(1e-9);
    let us: Vec<f64> = (0..=j).map(|i| arc[i] / arc[j].max(1e-9)).collect();
    let mut best: Option<Vec<DVec3>> = None;
    let mut best_min = -2.;
    for c in [1., 0.7, 0.45, 0.25] {
        let h = chord * c;
        let cand: Vec<DVec3> = us
            .iter()
            .map(|&u| {
                let (u2, u3) = (u * u, u * u * u);
                (2. * u3 - 3. * u2 + 1.) * a
                    + (u3 - 2. * u2 + u) * h * ta
                    + (-2. * u3 + 3. * u2) * b
                    + (u3 - u2) * h * tb
            })
            .collect();
        let mut chain = vec![a - 1e-4 * ta];
        chain.extend(&cand);
        chain.push(lp[j + 1]);
        let t2: Vec<DVec3> = chain
            .windows(2)
            .map(|w| (w[1] - w[0]) / (w[1] - w[0]).length().max(1e-300))
            .collect();
        let low = t2
            .windows(2)
            .map(|w| w[0].dot(w[1]))
            .fold(f64::INFINITY, f64::min);
        if low > best_min {
            best = Some(cand);
            best_min = low;
        }
        if low > 0.5 {
            break;
        }
    }
    let mut out = lp.to_vec();
    if let Some(best) = best {
        out[..=j].copy_from_slice(&best);
    }
    out
}

/// Leads (key, angle) to the cable with the nearest pack angle, sorted by
/// angle so neighbouring leads don't cross. Returns the mapping and the
/// leads left over.
fn assign(
    lead_angles: &[(usize, f64)],
    cable_angles: &[f64],
) -> (BTreeMap<usize, usize>, Vec<usize>) {
    let mut free: BTreeSet<usize> = (0..cable_angles.len()).collect();
    let mut sorted = lead_angles.to_vec();
    sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut mapping = BTreeMap::new();
    let mut left = Vec::new();
    for (key, theta) in sorted {
        let dist = |i: usize| ((cable_angles[i] - theta + PI).rem_euclid(TAU) - PI).abs();
        match free
            .iter()
            .copied()
            .min_by(|&x, &y| dist(x).total_cmp(&dist(y)))
        {
            Some(best) => {
                mapping.insert(key, best);
                free.remove(&best);
            }
            None => left.push(key),
        }
    }
    (mapping, left)
}

/// One guide path, for tie placement.
pub struct Guide {
    pub cl: Centerline,
    pub rho_max: f64,
    /// (rho, phi) per packed cable, in metres.
    pub offsets: Vec<(f64, f64)>,
    pub r_max: f64,
}

/// A packed cable's slot (1-based) and the lead paths at its ends.
#[derive(Clone, Copy, Debug, Default)]
pub struct BundleSlot {
    pub slot: usize,
    pub leads: [Option<usize>; 2],
}

/// What [`expand`] returns.
pub struct Expanded {
    pub cables: Vec<CablePath>,
    /// The input path each cable takes its tags from.
    pub sources: Vec<usize>,
    pub slots: Vec<Option<BundleSlot>>,
    pub guides: Vec<Guide>,
    pub notes: Vec<String>,
}

/// Bundle settings.
#[derive(Clone, Copy, Debug)]
pub struct BundleSettings {
    pub count: usize,
    pub twist_deg_m: f64,
    pub up: DVec3,
    pub subdivide: usize,
    pub tie_spacing: f64,
    pub tie_offset: f64,
    pub bulge: f64,
    pub fan_length: f64,
    pub connect: bool,
    pub snap: f64,
}

/// Guides become packed cables, leads their connector tails.
pub fn expand(paths: &[CablePath], b: &BundleSettings) -> Expanded {
    let (offsets, _outer) = pack(b.count);
    let rate = b.twist_deg_m.to_radians();
    let (guide_idx, links) = if b.connect {
        classify(paths, b.snap)
    } else {
        ((0..paths.len()).collect(), BTreeMap::new())
    };
    let mut by_guide: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for (&lead, &(gk, gw, lw)) in &links {
        by_guide.entry((gk, gw)).or_default().push((lead, lw));
    }
    let mut refined: Vec<Fine> = paths.iter().map(|p| refine_path(p, b.subdivide)).collect();
    let mut out = Expanded {
        cables: Vec::new(),
        sources: Vec::new(),
        slots: Vec::new(),
        guides: Vec::new(),
        notes: Vec::new(),
    };
    let mut connected = 0;
    let mut leftover = Vec::new();
    for &k in &guide_idx {
        let fine = refined[k].points.clone();
        let rad = refined[k].radius.clone();
        let given = refined[k].normals.clone();
        if fine.len() < 2 {
            continue;
        }
        let (t, n, _, _) = path_frames(&fine, b.up, given.as_deref(), 0., None);
        let bv: Vec<DVec3> = t
            .iter()
            .zip(&n)
            .map(|(t, n)| t.cross(*n).normalize_or_zero())
            .collect();
        let arc = arc_length(&fine);
        let positive: Vec<f64> = rad.iter().copied().filter(|&r| r > 0.).collect();
        let r_ref = if positive.is_empty() {
            0.
        } else {
            let mut v = positive.clone();
            v.sort_by(f64::total_cmp);
            let m = v.len();
            if m % 2 == 1 {
                v[m / 2]
            } else {
                0.5 * (v[m / 2 - 1] + v[m / 2])
            }
        };
        let factor = bulge_factor(&arc, b.tie_spacing, b.tie_offset, b.bulge);
        let psi0: Vec<f64> = arc.iter().map(|a| rate * a).collect();
        let rho_max = offsets.iter().map(|o| o.0).fold(0., f64::max) * r_ref;
        let fan = b.fan_length.max(0.01) * (rho_max + r_ref).max(1e-6);
        let last = fine.len() - 1;

        // A short curve attached to nothing is almost always a lead that
        // missed its snap: keep it a single tube and say how far off it is.
        let has_leads = by_guide.contains_key(&(k, 0)) || by_guide.contains_key(&(k, 1));
        if b.connect && b.count >= 2 && !has_leads && arc[last] < 16. * r_ref.max(1e-9) {
            let mut gap: Option<f64> = None;
            for &k2 in &guide_idx {
                let q = &paths[k2].points;
                if k2 == k || q.len() < 2 {
                    continue;
                }
                for own in [fine[0], fine[last]] {
                    for other in [q[0], q[q.len() - 1]] {
                        let d = (own - other).length();
                        gap = Some(gap.map_or(d, |g| g.min(d)));
                    }
                }
            }
            let mut msg = format!(
                "Bundle: short curve ({:.0} mm) attached to nothing, kept as a single tube",
                1e3 * arc[last]
            );
            if let Some(g) = gap {
                msg += &format!(
                    ", nearest guide end is {:.1} mm away (snap it or raise Bundle Snap)",
                    1e3 * g
                );
            }
            out.notes.push(msg);
            out.cables.push(CablePath {
                points: fine,
                radius: rad,
                normals: given,
                subdivide: Some(1),
            });
            out.sources.push(k);
            out.slots.push(None);
            continue;
        }

        // Leads per end, matched to the cables by exit angle.
        let mut lead_of: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for gw in 0..2 {
            let Some(entries) = by_guide.get(&(k, gw)) else {
                continue;
            };
            let e = if gw == 1 { last } else { 0 };
            let angles: Vec<f64> = offsets.iter().map(|o| o.1 + psi0[e]).collect();
            let mut lead_angles = Vec::new();
            for &(lead, lw) in entries {
                let lf = &mut refined[lead];
                if lw == 1 {
                    lf.points.reverse();
                    lf.radius.reverse();
                }
                lf.normals = None; // the connection first
                let d = lf.points[1.min(lf.points.len() - 1)] - lf.points[0];
                lead_angles.push((lead, d.dot(bv[e]).atan2(d.dot(n[e]))));
            }
            let (mapping, rest) = assign(&lead_angles, &angles);
            connected += mapping.len();
            for (lead, ci) in mapping {
                lead_of.insert((ci, gw), lead);
            }
            leftover.extend(rest);
        }

        for (ci, &(rho_f, phi)) in offsets.iter().enumerate() {
            let rho = rho_f * r_ref;
            let e_r: Vec<DVec3> = (0..fine.len())
                .map(|i| {
                    let psi = phi + psi0[i];
                    psi.cos() * n[i] + psi.sin() * bv[i]
                })
                .collect();
            let mut xs: Vec<DVec3> = (0..fine.len())
                .map(|i| fine[i] + rho * factor[i] * e_r[i])
                .collect();
            let mut rs = rad.clone();
            let mut ns = e_r.clone();
            for gw in 0..2 {
                let Some(&lead) = lead_of.get(&(ci, gw)) else {
                    continue;
                };
                let (lf, lr) = (&refined[lead].points, &refined[lead].radius);
                let e = if gw == 1 { last } else { 0 };
                let lead_arc = arc_length(lf).last().copied().unwrap_or(0.);
                let fan_lead = if lead_arc > 0. {
                    fan.min(0.5 * lead_arc)
                } else {
                    fan
                };
                let off = rho * factor[e] * e_r[e];
                let seam = fine[e] + off;
                let lp = lead_blend(lf, off, fan_lead);
                let lp = bridge(&lp, seam, if gw == 1 { t[last] } else { -t[0] }, fan_lead);
                if lp.len() > 1 {
                    let step = (lp[1] - lp[0]).length();
                    if step > fan && !out.notes.iter().any(|n| n.contains("coarser")) {
                        out.notes.push(format!(
                            "Bundle: a lead is sampled coarser than the fan ({:.0} over {:.0} \
                             mm); raise Curve Segments or Subdivide on the leads for a smooth \
                             fan-out",
                            1e3 * step,
                            1e3 * fan
                        ));
                    }
                }
                let zeros = vec![DVec3::ZERO; lp.len() - 1];
                if gw == 1 {
                    xs.extend_from_slice(&lp[1..]);
                    rs.extend_from_slice(&lr[1..]);
                    ns.extend(zeros);
                } else {
                    let mut x: Vec<DVec3> = lp[1..].iter().rev().copied().collect();
                    x.extend(xs);
                    xs = x;
                    let mut r: Vec<f64> = lr[1..].iter().rev().copied().collect();
                    r.extend(rs);
                    rs = r;
                    let mut nn = zeros;
                    nn.extend(ns);
                    ns = nn;
                }
            }
            out.cables.push(CablePath {
                points: xs,
                radius: rs,
                normals: Some(ns),
                subdivide: Some(1),
            });
            out.sources.push(k);
            out.slots.push(Some(BundleSlot {
                slot: ci + 1,
                leads: [
                    lead_of.get(&(ci, 0)).copied(),
                    lead_of.get(&(ci, 1)).copied(),
                ],
            }));
        }
        out.guides.push(Guide {
            cl: Centerline::new(fine.clone(), rad.clone(), t, n),
            rho_max,
            offsets: offsets.iter().map(|&(r, p)| (r * r_ref, p)).collect(),
            r_max: if rad.is_empty() {
                r_ref
            } else {
                rad.iter().copied().fold(f64::MIN, f64::max)
            },
        });
    }
    leftover.sort();
    for lead in &leftover {
        let f = &refined[*lead];
        out.cables.push(CablePath {
            points: f.points.clone(),
            radius: f.radius.clone(),
            normals: f.normals.clone(),
            subdivide: Some(1),
        });
        out.sources.push(*lead);
        out.slots.push(None);
    }
    if connected > 0 {
        out.notes.push(format!(
            "Bundle: {connected} lead(s) connected to their cables"
        ));
    }
    if !leftover.is_empty() {
        out.notes.push(format!(
            "Bundle: {} lead(s) more than free cables; they stay single tubes (raise Bundle \
             Count? For a sheath with wires coming out of it set Bundle Count to 0)",
            leftover.len()
        ));
    }
    if !b.connect && paths.len() > 1 {
        let meet = (0..paths.len()).any(|a| {
            (a + 1..paths.len()).any(|c| {
                let (pa, pc) = (&paths[a].points, &paths[c].points);
                if pa.is_empty() || pc.is_empty() {
                    return false;
                }
                let tol = b
                    .snap
                    .max(
                        0.25 * median_radius(&paths[a].radius).min(median_radius(&paths[c].radius)),
                    )
                    .max(1e-6);
                [pa[0], pa[pa.len() - 1]].iter().any(|x| {
                    [pc[0], pc[pc.len() - 1]]
                        .iter()
                        .any(|y| (*x - *y).length() <= tol)
                })
            })
        });
        if meet {
            out.notes.push(
                "Bundle: curves meeting at an end stay separate cables here; Connect Leads joins \
                 them into the loom; Bundle Count 0 builds a sheath with wires"
                    .into(),
            );
        }
    }
    out
}

/// One tie: where it sits and how it is turned (columns: x radial, y
/// across, z along the cable).
#[derive(Clone, Debug)]
pub struct TieInstance {
    pub pos: DVec3,
    pub m: DMat3,
    pub guide: usize,
    /// The cable radius at the tie.
    pub radius: f64,
    /// The turn on top of the pack's twist.
    pub extra: f64,
}

/// Tie settings.
#[derive(Clone, Copy, Debug)]
pub struct TieSettings {
    pub spacing: f64,
    pub offset: f64,
    pub twist_deg_m: f64,
    pub rotation_deg: f64,
    pub jitter: f64,
    pub seed: i64,
}

/// The ties along every guide, every Spacing from Offset, no centre closer
/// to an end than its guide's margin. Rotation = the pack's twist plus
/// Tie Rotation plus jitter (a share of a full turn, from the seed, the
/// guide and the tie). Returns the ties and whether some were left out.
pub fn ties(guides: &[Guide], t: &TieSettings, margins: &[f64]) -> (Vec<TieInstance>, bool) {
    let mut out = Vec::new();
    let mut clipped = false;
    if t.spacing <= 1e-9 {
        return (out, clipped);
    }
    let rate = t.twist_deg_m.to_radians();
    for (gi, g) in guides.iter().enumerate() {
        let cl = &g.cl;
        let margin = margins.get(gi).copied().unwrap_or(0.);
        let mut j = ((margin - t.offset) / t.spacing - 1e-9).ceil() as i64;
        let mut placed = 0;
        loop {
            let s = t.offset + j as f64 * t.spacing;
            // The tie's own number keeps its jitter when the row slides.
            let key = if j >= 0 {
                (j + 1) as usize
            } else {
                (1usize << 31) + (-j) as usize
            };
            j += 1;
            if s > cl.length - margin + 1e-12 {
                break;
            }
            if s < margin - 1e-12 {
                continue;
            }
            if placed >= MAX_TIES {
                clipped = true;
                break;
            }
            let q = cl.at(s);
            let b = q.tan.cross(q.nrm);
            if b.length() < 1e-12 {
                continue;
            }
            let b = b.normalize();
            let mut rng = Rng::new(t.seed, gi, key);
            let ang =
                rate * s + t.rotation_deg.to_radians() + t.jitter * TAU * rng.uniform(-0.5, 0.5);
            let (c, sn) = (ang.cos(), ang.sin());
            let n2 = c * q.nrm + sn * b;
            let b2 = -sn * q.nrm + c * b;
            out.push(TieInstance {
                pos: q.pos,
                m: DMat3::from_cols(n2, b2, q.tan),
                guide: gi,
                radius: q.rad,
                extra: ang - rate * s,
            });
            placed += 1;
        }
    }
    (out, clipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: DVec3, b: DVec3, n: usize, r: f64) -> CablePath {
        CablePath {
            points: (0..n)
                .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
                .collect(),
            radius: vec![r; n],
            normals: None,
            subdivide: None,
        }
    }

    #[test]
    fn packs_are_rings_then_hexagons() {
        let (p, outer) = pack(3);
        assert_eq!(p.len(), 3);
        assert!(outer > 2.);
        let (p, _) = pack(7);
        assert_eq!(p[0], (0., 0.));
        assert_eq!(p.len(), 7);
        assert_eq!(pack(19).0.len(), 19);
    }

    #[test]
    fn a_guide_packs_its_cables_and_leads_connect() {
        let guide = line(DVec3::ZERO, DVec3::new(0., 0., 0.3), 7, 0.002);
        let lead = line(
            DVec3::new(0., 0., 0.3),
            DVec3::new(0.03, 0., 0.33),
            5,
            0.002,
        );
        let b = BundleSettings {
            count: 3,
            twist_deg_m: 0.,
            up: DVec3::Y,
            subdivide: 1,
            tie_spacing: 0.05,
            tie_offset: 0.,
            bulge: 0.,
            fan_length: 4.,
            connect: true,
            snap: 0.005,
        };
        let e = expand(&[guide, lead], &b);
        assert_eq!(e.cables.len(), 3);
        assert_eq!(e.guides.len(), 1);
        let with_lead = e
            .slots
            .iter()
            .flatten()
            .filter(|s| s.leads[1] == Some(1))
            .count();
        assert_eq!(with_lead, 1);
        let (t, clipped) = ties(
            &e.guides,
            &TieSettings {
                spacing: 0.05,
                offset: 0.,
                twist_deg_m: 0.,
                rotation_deg: 0.,
                jitter: 0.,
                seed: 1,
            },
            &[0.01],
        );
        assert!(!clipped);
        assert_eq!(t.len(), 5);
    }
}
