// Index loops over parallel arrays, as in the kit.
#![allow(clippy::needless_range_loop)]
//! The rod system of Cable Sim: quaternions and the graph of particles,
//! segments and joints the solver works on.
//!
//! Ported from qkCableKit `libs/qkcable/quat.py` and `libs/qkcable/graph.py`
//! (MIT, Copyright (c) 2026 Leonard Billeke; notice in
//! `docs/licenses/qkcablekit/LICENSE`).
//!
//! Resampled polylines (one per cable or wire, a radius per point) become
//! particles; shared end points merge into one particle, so junctions need
//! nothing more. Every segment carries a quaternion frame (a discrete
//! Cosserat rod); joints between consecutive segments carry the bending
//! and twisting compliance.
use glam::DVec3;
use std::collections::BTreeMap;

/// A quaternion (w, x, y, z).
pub type Q = [f64; 4];

pub mod quat {
    use super::Q;
    use glam::DVec3;

    /// Hamilton product a b.
    pub fn mul(a: Q, b: Q) -> Q {
        let [aw, ax, ay, az] = a;
        let [bw, bx, by, bz] = b;
        [
            aw * bw - ax * bx - ay * by - az * bz,
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
        ]
    }
    pub fn conj(q: Q) -> Q {
        [q[0], -q[1], -q[2], -q[3]]
    }
    pub fn normalize(q: Q) -> Q {
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        let n = if n < 1e-30 { 1. } else { n };
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    }
    pub fn im(q: Q) -> DVec3 {
        DVec3::new(q[1], q[2], q[3])
    }
    /// The third director R(q) e3: the cable's direction in the segment.
    pub fn d3(q: Q) -> DVec3 {
        let [w, x, y, z] = q;
        DVec3::new(
            2. * (x * z + w * y),
            2. * (y * z - w * x),
            1. - 2. * (x * x + y * y),
        )
    }
    /// Smallest rotation taking unit `a` onto unit `b`.
    pub fn from_two_vectors(a: DVec3, b: DVec3) -> Q {
        let c = a.cross(b);
        let mut q = [1. + a.dot(b), c.x, c.y, c.z];
        if q[0] < 1e-12 {
            let helper = if a.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
            let ax = a.cross(helper).normalize();
            q = [0., ax.x, ax.y, ax.z];
        }
        normalize(q)
    }
    /// Rotates `v` by `q`.
    pub fn rotate(q: Q, v: DVec3) -> DVec3 {
        im(mul(mul(q, [0., v.x, v.y, v.z]), conj(q)))
    }
    /// q ← exp(θ/2) q, exactly.
    pub fn rotate_by(q: Q, theta: DVec3) -> Q {
        let ang = theta.length();
        let half = 0.5 * ang;
        let k = if ang > 1e-12 {
            half.sin() / ang.max(1e-30)
        } else {
            0.5
        };
        normalize(mul([half.cos(), k * theta.x, k * theta.y, k * theta.z], q))
    }
    /// From a rotation matrix given as rows (row-vector convention,
    /// p' = p M); the columns of `m` as the kit's `from_matrix(R)` takes
    /// them are cleaned up by Gram-Schmidt first.
    pub fn from_matrix(r: [[f64; 3]; 3]) -> Q {
        let col = |j: usize| DVec3::new(r[0][j], r[1][j], r[2][j]);
        let c0 = col(0).normalize();
        let c1 = (col(1) - c0 * c0.dot(col(1))).normalize();
        let c2 = c0.cross(c1);
        let m = [[c0.x, c1.x, c2.x], [c0.y, c1.y, c2.y], [c0.z, c1.z, c2.z]];
        let t = m[0][0] + m[1][1] + m[2][2];
        let q = if t > 0. {
            let s = (t + 1.).sqrt() * 2.;
            [
                0.25 * s,
                (m[2][1] - m[1][2]) / s,
                (m[0][2] - m[2][0]) / s,
                (m[1][0] - m[0][1]) / s,
            ]
        } else {
            let d = [m[0][0], m[1][1], m[2][2]];
            // numpy's argmax: the first of equals.
            let i = if d[0] >= d[1] && d[0] >= d[2] {
                0
            } else if d[1] >= d[2] {
                1
            } else {
                2
            };
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let s = (m[i][i] - m[j][j] - m[k][k] + 1.).sqrt() * 2.;
            let mut q = [0.; 4];
            q[0] = (m[k][j] - m[j][k]) / s;
            q[1 + i] = 0.25 * s;
            q[1 + j] = (m[j][i] + m[i][j]) / s;
            q[1 + k] = (m[k][i] + m[i][k]) / s;
            q
        };
        normalize(q)
    }
}

/// Material presets: (effective E [Pa], density [kg/m³], Poisson ratio),
/// calibrated with a cantilever test.
pub const PRESETS: [(&str, f64, f64, f64); 4] = [
    ("silicone", 10e6, 2000., 0.4),
    ("sheath_soft", 40e6, 2400., 0.4),
    ("strand", 60e6, 2800., 0.4),
    ("sheath_stiff", 200e6, 2800., 0.4),
];

/// All state and structure of a cable system.
#[derive(Clone, Debug, Default)]
pub struct RodSystem {
    pub x: Vec<DVec3>,
    pub x_rest: Vec<DVec3>,
    pub radius: Vec<f64>,
    /// Mass per particle [kg]; the Goal morph's springs scale with it.
    pub mass: Vec<f64>,
    /// Inverse mass, 0 = pinned.
    pub w: Vec<f64>,
    pub seg: Vec<[usize; 2]>,
    /// Rest length per segment.
    pub l: Vec<f64>,
    pub q: Vec<Q>,
    #[allow(dead_code)] // kept as the kit builds it; nothing reads it yet
    pub q_rest: Vec<Q>,
    /// Inverse inertia weight, 0 = pinned.
    pub wq: Vec<f64>,
    pub joint: Vec<[usize; 2]>,
    pub lbar: Vec<f64>,
    /// Rest Darboux vector, as Im(conj(q_j) q_k).
    pub omega0: Vec<DVec3>,
    /// Compliance bend/bend/twist.
    pub alpha: Vec<[f64; 3]>,
    /// Per rod: particle indices in order.
    pub rods: Vec<Vec<usize>>,
    #[allow(dead_code)] // kept as the kit builds it; nothing reads it yet
    pub rod_segs: Vec<Vec<usize>>,
    /// Per rod: the input polyline it comes from.
    pub rod_source: Vec<usize>,
}

impl RodSystem {
    pub fn pin_particle(&mut self, i: usize) {
        self.w[i] = 0.;
    }
    /// Locks a segment's direction (a clamp's exit). The joints next to it
    /// bend only on their free half.
    pub fn pin_segment(&mut self, i: usize) {
        if self.wq[i] == 0. {
            return;
        }
        self.wq[i] = 0.;
        for (j, a) in self.joint.iter().zip(self.alpha.iter_mut()) {
            if j[0] == i || j[1] == i {
                for v in a.iter_mut() {
                    *v *= 0.5;
                }
            }
        }
    }
}

/// Global particle ids; end points closer than `tol` share one.
fn merge_endpoints(polylines: &[Vec<DVec3>], tol: f64) -> (Vec<DVec3>, Vec<Vec<usize>>) {
    let mut positions: Vec<DVec3> = Vec::new();
    let mut end_index: Vec<(DVec3, usize)> = Vec::new();
    let mut rods = Vec::new();
    for pts in polylines {
        let n = pts.len();
        let mut ids = Vec::with_capacity(n);
        for (i, &p) in pts.iter().enumerate() {
            let is_end = i == 0 || i == n - 1;
            let mut gid = None;
            if is_end {
                gid = end_index
                    .iter()
                    .find(|(q, _)| (*q - p).length() <= tol)
                    .map(|e| e.1);
            }
            let g = gid.unwrap_or_else(|| {
                positions.push(p);
                if is_end {
                    end_index.push((p, positions.len() - 1));
                }
                positions.len() - 1
            });
            ids.push(g);
        }
        rods.push(ids);
    }
    (positions, rods)
}

/// Junctions: an end within `tol` of another polyline's inner point snaps
/// onto it and splits that polyline there; an end near another end snaps
/// onto that end. Returns the pieces, their radii and sources.
pub fn split_at_junctions(
    polylines: &[Vec<DVec3>],
    radii: &[Vec<f64>],
    tol: f64,
) -> (Vec<Vec<DVec3>>, Vec<Vec<f64>>, Vec<usize>) {
    let mut pl: Vec<Vec<DVec3>> = polylines.to_vec();
    let n = pl.len();
    let mut cuts: Vec<std::collections::BTreeSet<usize>> = vec![Default::default(); n];
    for a in 0..n {
        for end in [0usize, 1] {
            let ei = if end == 0 { 0 } else { pl[a].len() - 1 };
            let e = pl[a][ei];
            let mut best: Option<(f64, usize, usize, bool)> = None;
            for b in 0..n {
                if b == a {
                    continue;
                }
                let (j, dj) = pl[b]
                    .iter()
                    .enumerate()
                    .map(|(j, p)| (j, (*p - e).length()))
                    .fold(
                        (0, f64::INFINITY),
                        |acc, x| if x.1 < acc.1 { x } else { acc },
                    );
                let inner = 0 < j && j < pl[b].len() - 1;
                let spacing = (pl[b][1] - pl[b][0]).length();
                let reach = tol + if inner { 0.5 * spacing } else { 0. };
                if dj <= reach && best.is_none_or(|bb| dj < bb.0) {
                    best = Some((dj, b, j, inner));
                }
            }
            let Some((_, b, j, inner)) = best else {
                continue;
            };
            if inner {
                pl[b][j] = e;
                cuts[b].insert(j);
            } else {
                pl[a][ei] = pl[b][j];
            }
        }
    }
    let (mut op, mut or, mut os) = (Vec::new(), Vec::new(), Vec::new());
    for b in 0..n {
        let mut marks = vec![0];
        marks.extend(cuts[b].iter().copied());
        marks.push(pl[b].len() - 1);
        for w in marks.windows(2) {
            let (lo, hi) = (w[0], w[1]);
            if hi < lo + 1 {
                continue;
            }
            op.push(pl[b][lo..=hi].to_vec());
            or.push(radii[b][lo..=hi].to_vec());
            os.push(b);
        }
    }
    (op, or, os)
}

/// Orients all rods as one flow away from a free end of the thickest rod,
/// so every junction has one incoming segment.
fn orient_rods(rods: Vec<Vec<usize>>, radii: Vec<Vec<f64>>) -> (Vec<Vec<usize>>, Vec<Vec<f64>>) {
    let n = rods.len();
    if n == 1 {
        return (rods, radii);
    }
    let mut ends: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (r, ids) in rods.iter().enumerate() {
        for e in [ids[0], ids[ids.len() - 1]] {
            ends.entry(e).or_default().push(r);
        }
    }
    let maxr = |v: &Vec<f64>| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut thickest = 0;
    for r in 1..n {
        if maxr(&radii[r]) > maxr(&radii[thickest]) {
            thickest = r;
        }
    }
    let ids = &rods[thickest];
    let start_free = ends[&ids[0]].len() <= ends[&ids[ids.len() - 1]].len();
    let mut oriented: Vec<Option<Vec<usize>>> = vec![None; n];
    let mut out_r: Vec<Option<Vec<f64>>> = vec![None; n];
    let mut queue = std::collections::VecDeque::from([(
        thickest,
        if start_free {
            ids[0]
        } else {
            ids[ids.len() - 1]
        },
    )]);
    let mut seen = std::collections::BTreeSet::from([thickest]);
    while let Some((r, entry)) = queue.pop_front() {
        let (mut ir, mut rr) = (rods[r].clone(), radii[r].clone());
        if ir[0] != entry {
            ir.reverse();
            rr.reverse();
        }
        let tail = ir[ir.len() - 1];
        oriented[r] = Some(ir);
        out_r[r] = Some(rr);
        for &o in ends.get(&tail).map_or(&[][..], |v| v) {
            if seen.insert(o) {
                queue.push_back((o, tail));
            }
        }
    }
    let rods_o = oriented
        .into_iter()
        .zip(rods)
        .map(|(o, r)| o.unwrap_or(r))
        .collect();
    let radii_o = out_r
        .into_iter()
        .zip(radii)
        .map(|(o, r)| o.unwrap_or(r))
        .collect();
    (rods_o, radii_o)
}

/// What [`build`] takes besides the polylines.
#[derive(Clone, Debug)]
pub struct BuildSettings {
    /// (E, density, Poisson ratio).
    pub preset: (f64, f64, f64),
    /// Multiplies EI and GJ.
    pub stiffness: f64,
    /// 1: the drawn shape is stress-free, 0: a straight cable.
    pub rest_shape: f64,
    pub merge_tol: f64,
    pub junction_tol: f64,
    /// Stiffness factor per input polyline (`cable_stiffness`).
    pub factors: Option<Vec<f64>>,
}

impl Default for BuildSettings {
    fn default() -> Self {
        Self {
            preset: (PRESETS[1].1, PRESETS[1].2, PRESETS[1].3),
            stiffness: 1.,
            rest_shape: 1.,
            merge_tol: 1e-6,
            junction_tol: 0.,
            factors: None,
        }
    }
}

/// A rod system from resampled polylines.
pub fn build(
    polylines: &[Vec<DVec3>],
    radii: &[Vec<f64>],
    b: &BuildSettings,
) -> crate::Result<RodSystem> {
    let (e_mod, rho, nu) = b.preset;
    let (polylines, radii, sources) = if b.junction_tol > 0. && polylines.len() > 1 {
        split_at_junctions(polylines, radii, b.junction_tol)
    } else {
        (
            polylines.to_vec(),
            radii.to_vec(),
            (0..polylines.len()).collect(),
        )
    };
    let (x, rods) = merge_endpoints(&polylines, b.merge_tol);
    let (rods, radii) = orient_rods(rods, radii);
    let p_count = x.len();
    let mut radius: Vec<f64> = vec![0.; p_count];
    for (ids, rad) in rods.iter().zip(&radii) {
        for (&i, &r) in ids.iter().zip(rad) {
            radius[i] = radius[i].max(r);
        }
    }
    let mut seg = Vec::new();
    let mut rod_segs = Vec::new();
    for ids in &rods {
        let first = seg.len();
        seg.extend(ids.windows(2).map(|w| [w[0], w[1]]));
        rod_segs.push((first..seg.len()).collect::<Vec<_>>());
    }
    let d: Vec<DVec3> = seg.iter().map(|s| x[s[1]] - x[s[0]]).collect();
    let l: Vec<f64> = d.iter().map(|v| v.length()).collect();
    if l.iter().any(|&v| v < 1e-12) {
        return Err("Cable Sim: a segment of zero length in the input".into());
    }
    let t: Vec<DVec3> = d.iter().zip(&l).map(|(v, l)| *v / *l).collect();
    let seg_r: Vec<f64> = radii
        .iter()
        .flat_map(|rad| rad.windows(2).map(|w| 0.5 * (w[0] + w[1])))
        .collect();
    let seg_f: Vec<f64> = rods
        .iter()
        .zip(&sources)
        .flat_map(|(ids, &src)| {
            let f = b.factors.as_ref().map_or(1., |v| v[src]);
            std::iter::repeat_n(f, ids.len() - 1)
        })
        .collect();
    let mut mass = vec![0.; p_count];
    for (k, s) in seg.iter().enumerate() {
        let m = rho * std::f64::consts::PI * seg_r[k] * seg_r[k] * l[k];
        mass[s[0]] += 0.5 * m;
        mass[s[1]] += 0.5 * m;
    }
    // Joints: consecutive segments, and at shared particles the incoming
    // segment with every outgoing one.
    let mut joints: Vec<[usize; 2]> = Vec::new();
    let mut incoming: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (segs, ids) in rod_segs.iter().zip(&rods) {
        joints.extend(segs.windows(2).map(|w| [w[0], w[1]]));
        incoming
            .entry(ids[ids.len() - 1])
            .or_default()
            .push(segs[segs.len() - 1]);
    }
    for (segs, ids) in rod_segs.iter().zip(&rods) {
        for &j in incoming.get(&ids[0]).map_or(&[][..], |v| v) {
            if j != segs[0] {
                joints.push([j, segs[0]]);
            }
        }
    }
    // Frames: parallel transport; a child rod starts from its incoming
    // segment's frame.
    let s_count = seg.len();
    let mut q = vec![[1., 0., 0., 0.]; s_count];
    let mut done = vec![false; s_count];
    let firsts: std::collections::BTreeSet<usize> = rod_segs.iter().map(|s| s[0]).collect();
    let mut parent_of_first: BTreeMap<usize, usize> = BTreeMap::new();
    for &[j, k] in &joints {
        if firsts.contains(&k) {
            parent_of_first.insert(k, j);
        }
    }
    let mut pending: std::collections::VecDeque<usize> = (0..rods.len()).collect();
    let mut guard = 0;
    while let Some(r) = pending.pop_front() {
        guard += 1;
        if guard > 4 * rods.len() + 4 {
            break;
        }
        let segs = &rod_segs[r];
        let parent = parent_of_first.get(&segs[0]).copied();
        if let Some(p) = parent
            && !done[p]
        {
            pending.push_back(r);
            continue;
        }
        q[segs[0]] = match parent {
            None => quat::from_two_vectors(DVec3::Z, t[segs[0]]),
            Some(p) => quat::mul(quat::from_two_vectors(t[p], t[segs[0]]), q[p]),
        };
        done[segs[0]] = true;
        for w in segs.windows(2) {
            q[w[1]] = quat::normalize(quat::mul(quat::from_two_vectors(t[w[0]], t[w[1]]), q[w[0]]));
            done[w[1]] = true;
        }
    }
    let w: Vec<f64> = mass.iter().map(|m| 1. / m).collect();
    let wq = seg
        .iter()
        .zip(&l)
        .map(|(s, l)| (w[s[0]] + w[s[1]]) / (4. * l * l))
        .collect();
    let mut sys = RodSystem {
        x: x.clone(),
        x_rest: x,
        radius,
        mass,
        w,
        seg,
        l: l.clone(),
        q: q.clone(),
        q_rest: q.clone(),
        wq,
        rods,
        rod_segs,
        rod_source: sources,
        ..Default::default()
    };
    for &[j, k] in &joints {
        let lbar = 0.5 * (l[j] + l[k]);
        let omega0 = quat::im(quat::mul(quat::conj(q[j]), q[k])) * b.rest_shape;
        let rj = seg_r[j].min(seg_r[k]);
        let fj = if seg_r[j] <= seg_r[k] {
            seg_f[j]
        } else {
            seg_f[k]
        };
        let inertia = 0.25 * std::f64::consts::PI * rj.powi(4);
        let ei = e_mod * inertia * b.stiffness * fj;
        let gj = e_mod / (2. * (1. + nu)) * 2. * inertia * b.stiffness * fj;
        let ab = lbar / (4. * ei.max(1e-30));
        sys.alpha.push([ab, ab, lbar / (4. * gj.max(1e-30))]);
        sys.lbar.push(lbar);
        sys.omega0.push(omega0);
    }
    sys.joint = joints;
    Ok(sys)
}

/// Bulges exactly planar drawings a little out of their plane
/// (`amount` radii, zero at the ends), so the solver doesn't sit on the
/// symmetric branch until rounding tips it. Returns how many were bent.
pub fn break_symmetry(
    polylines: &mut [Vec<DVec3>],
    radii: &[Vec<f64>],
    amount: f64,
    flat: f64,
) -> usize {
    let mut bent = 0;
    for (pts, r) in polylines.iter_mut().zip(radii) {
        if pts.len() < 3 {
            continue;
        }
        let mean = pts.iter().copied().sum::<DVec3>() / pts.len() as f64;
        // Plane from the covariance: its smallest eigenvector.
        let mut c = [[0.; 3]; 3];
        for p in pts.iter() {
            let d = *p - mean;
            for i in 0..3 {
                for j in 0..3 {
                    c[i][j] += d[i] * d[j];
                }
            }
        }
        let (vals, vecs) = sym_eigen3(c);
        // Singular values are the square roots of the eigenvalues.
        let (s_max, s_min) = (vals[2].max(0.).sqrt(), vals[0].max(0.).sqrt());
        if s_max <= 0. || s_min > flat * s_max {
            continue;
        }
        let mut normal = vecs[0].normalize();
        let big = (0..3)
            .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
            .unwrap_or(0);
        if normal[big] < 0. {
            normal = -normal;
        }
        let mut s = vec![0.];
        for w in pts.windows(2) {
            s.push(s[s.len() - 1] + (w[1] - w[0]).length());
        }
        let total = s[s.len() - 1];
        if total <= 0. {
            continue;
        }
        let rr = r.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for (p, si) in pts.iter_mut().zip(&s) {
            *p += normal * (amount * rr * (std::f64::consts::PI * si / total).sin());
        }
        bent += 1;
    }
    bent
}

/// Eigenvalues (ascending) and unit eigenvectors of a symmetric 3x3
/// matrix, by Jacobi rotations.
fn sym_eigen3(mut a: [[f64; 3]; 3]) -> ([f64; 3], [DVec3; 3]) {
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..64 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-300 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2. * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
            let t = if theta == 0. { 1. } else { t };
            let c = 1. / (t * t + 1.).sqrt();
            let s = t * c;
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut idx = [0, 1, 2];
    idx.sort_by(|&i, &j| a[i][i].total_cmp(&a[j][j]));
    let vals = idx.map(|i| a[i][i]);
    let vecs = idx.map(|i| DVec3::new(v[0][i], v[1][i], v[2][i]));
    (vals, vecs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quaternion_helpers_agree() {
        let q = quat::from_two_vectors(DVec3::Z, DVec3::X);
        assert!((quat::d3(q) - DVec3::X).length() < 1e-12);
        assert!((quat::rotate(q, DVec3::Z) - DVec3::X).length() < 1e-12);
        let r = quat::rotate_by(
            [1., 0., 0., 0.],
            DVec3::new(0., std::f64::consts::FRAC_PI_2, 0.),
        );
        assert!((quat::d3(r) - DVec3::X).length() < 1e-12);
    }

    #[test]
    fn a_flat_curve_bulges_out_of_its_plane() {
        let mut p = vec![
            (0..9)
                .map(|i| DVec3::new(0.1 * i as f64, 0.02 * (i as f64).sin(), 0.))
                .collect::<Vec<_>>(),
        ];
        assert_eq!(break_symmetry(&mut p, &[vec![0.002; 9]], 0.1, 1e-3), 1);
        assert!(p[0][4].z > 0. && p[0][0].z.abs() < 1e-15);
    }

    #[test]
    fn a_wire_on_a_cable_end_shares_its_particle() {
        let a: Vec<DVec3> = (0..5).map(|i| DVec3::new(0.1 * i as f64, 0., 0.)).collect();
        let b: Vec<DVec3> = (0..4)
            .map(|i| DVec3::new(0.4, 0.1 * i as f64, 0.))
            .collect();
        let s = build(
            &[a, b],
            &[vec![0.003; 5], vec![0.001; 4]],
            &BuildSettings::default(),
        )
        .unwrap();
        assert_eq!(s.x.len(), 8);
        assert_eq!(s.joint.len(), 3 + 2 + 1);
        assert!(
            (s.radius[4] - 0.003).abs() < 1e-15,
            "the sheath's radius wins"
        );
    }
}
