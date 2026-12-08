// Index loops over parallel arrays, as in the kit.
#![allow(clippy::needless_range_loop)]
//! The quasi-static solver of Cable Sim (a discrete Cosserat rod).
//!
//! Ported from qkCableKit `libs/qkcable/newton.py` (MIT, Copyright (c) 2026
//! Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! Proximal point steps on the potential energy (implicit Euler with zero
//! velocity), linearised round the current pose; the Schur complement is
//! the XPBD system
//!
//! ```text
//! (J W Jᵀ + α/dt²) Δλ = −C − J (dt² g)      Δx = dt² g + W Jᵀ Δλ
//! ```
//!
//! A Newton step on all constraints at once, so a short stiff cable acts
//! as a cantilever, not a rope. Unbranched cables are solved block
//! tridiagonally, branched ones densely. Contacts are hard, one slot per
//! particle and per segment midpoint, chosen by an active set.
use crate::cable_sim_rod::{Q, RodSystem, quat};
use glam::DVec3;
use std::collections::BTreeSet;

pub const GRAVITY: DVec3 = DVec3::new(0., -9.81, 0.);

type M3 = [[f64; 3]; 3];
const Z3: M3 = [[0.; 3]; 3];

fn eye(s: f64) -> M3 {
    [[s, 0., 0.], [0., s, 0.], [0., 0., s]]
}
fn mm(a: &M3, b: &M3) -> M3 {
    let mut o = Z3;
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}
/// a bᵀ.
fn mmt(a: &M3, b: &M3) -> M3 {
    let mut o = Z3;
    for i in 0..3 {
        for j in 0..3 {
            o[i][j] = (0..3).map(|k| a[i][k] * b[j][k]).sum();
        }
    }
    o
}
fn scale(a: &M3, s: f64) -> M3 {
    a.map(|r| r.map(|v| v * s))
}
/// I·w⊥ − dd(w⊥ − w∥): w∥ along `n`, w⊥ across.
fn split_weight(n: DVec3, along: f64, across: f64) -> M3 {
    let mut o = Z3;
    for i in 0..3 {
        for j in 0..3 {
            let nn = n[i] * n[j];
            o[i][j] = across * (if i == j { 1. } else { 0. } - nn) + along * nn;
        }
    }
    o
}
fn row(v: DVec3, s: f64) -> M3 {
    [[v.x * s, v.y * s, v.z * s], [0.; 3], [0.; 3]]
}

/// L(a): a p = L(a) p.
fn left(a: Q) -> [[f64; 4]; 4] {
    let [w, x, y, z] = a;
    [[w, -x, -y, -z], [x, w, -z, y], [y, z, w, -x], [z, -y, x, w]]
}
/// R(b): p b = R(b) p.
fn right(b: Q) -> [[f64; 4]; 4] {
    let [w, x, y, z] = b;
    [[w, -x, -y, -z], [x, w, z, -y], [y, -z, w, x], [z, y, -x, w]]
}

/// Solves a x = b in place for `nrhs` right-hand sides (b is n×nrhs, row
/// major), by Gaussian elimination with partial pivoting.
pub fn solve_dense(a: &mut [f64], n: usize, b: &mut [f64], nrhs: usize) {
    for c in 0..n {
        let p = (c..n)
            .max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs()))
            .unwrap_or(c);
        if p != c {
            for k in 0..n {
                a.swap(c * n + k, p * n + k);
            }
            for k in 0..nrhs {
                b.swap(c * nrhs + k, p * nrhs + k);
            }
        }
        let piv = a[c * n + c];
        if piv.abs() < 1e-300 {
            continue;
        }
        for i in c + 1..n {
            let f = a[i * n + c] / piv;
            if f == 0. {
                continue;
            }
            for k in c..n {
                a[i * n + k] -= f * a[c * n + k];
            }
            for k in 0..nrhs {
                b[i * nrhs + k] -= f * b[c * nrhs + k];
            }
        }
    }
    for c in (0..n).rev() {
        let piv = a[c * n + c];
        for k in 0..nrhs {
            let mut v = b[c * nrhs + k];
            for j in c + 1..n {
                v -= a[c * n + j] * b[j * nrhs + k];
            }
            b[c * nrhs + k] = if piv.abs() < 1e-300 { 0. } else { v / piv };
        }
    }
}

/// The user stopped the bake.
#[derive(Debug)]
pub struct Aborted;

/// Solver settings.
pub struct Settings {
    /// Proximal step size [s].
    pub dt: f64,
    pub max_steps: usize,
    /// Asked every 25 Newton steps; false aborts.
    pub poll: Option<Box<dyn FnMut() -> bool>>,
    /// Converged: largest step below tol × radius.
    pub tol: f64,
    /// With colliders: largest move per step, in radii.
    pub step_limit: f64,
    /// Without colliders: per step, in segment lengths.
    pub free_limit: f64,
    pub collide: bool,
    /// Experimental, off by default.
    pub friction: f64,
    pub tol_contact: f64,
    /// Pins and colliders move at most substep × radius per substep.
    pub substep: f64,
    /// EA = factor × E × A (the copper carries the tension).
    pub axial_factor: f64,
    pub gravity: DVec3,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dt: 0.5,
            max_steps: 400,
            poll: None,
            tol: 1e-3,
            step_limit: 0.5,
            free_limit: 2.,
            collide: false,
            friction: 0.,
            tol_contact: 1e-2,
            substep: 1.,
            axial_factor: 100.,
            gravity: GRAVITY,
        }
    }
}

/// Quality levels: (segment length, collision spacing, substep,
/// contact tolerance, step limit), in radii.
pub fn settings_for(quality: &str) -> Settings {
    let (substep, tol_contact, step_limit) = match quality {
        "fine" => (1., 1e-2, 0.5),
        _ => (3., 2e-2, 1.),
    };
    Settings {
        substep,
        tol_contact,
        step_limit,
        ..Default::default()
    }
}
/// Segment length and collision point spacing of a quality, in radii.
pub fn quality_lengths(quality: &str) -> (f64, f64) {
    match quality {
        "fine" => (3., 0.5),
        _ => (4., 0.5),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    #[allow(dead_code)] // read by the tests and the parity dump
    pub steps: usize,
    pub converged: bool,
    pub residual: f64,
}

/// Distances and normals of the contacts: per particle (φ, n, d) and per
/// segment midpoint (φ, n); φ = distance − (radius + skin), ∞ out of reach.
pub struct Contacts {
    pub phi_p: Vec<f64>,
    pub n_p: Vec<DVec3>,
    pub phi_m: Vec<f64>,
    pub n_m: Vec<DVec3>,
}

/// The incidence structure of a rod system; [`Newton::relax`] solves.
pub struct Newton {
    s_count: usize,
    j_count: usize,
    p_count: usize,
    c_part: usize,
    c_mid: usize,
    nc: usize,
    e_con: Vec<usize>,
    e_dof: Vec<usize>,
    slices: [usize; 9],
    p1: Vec<usize>,
    p2: Vec<usize>,
    alpha: Vec<[f64; 3]>,
    pub lam_s: Vec<DVec3>,
    w_eff: Vec<f64>,
    act_p: Vec<bool>,
    act_m: Vec<bool>,
    n_p: Vec<DVec3>,
    n_m: Vec<DVec3>,
    phi_p: Vec<f64>,
    phi_m: Vec<f64>,
    raw_p: Vec<f64>,
    raw_m: Vec<f64>,
    kappa: Vec<f64>,
    lam_c: Vec<f64>,
    cand: Option<(Vec<bool>, Vec<bool>)>,
    /// Goal spring stiffness per particle [N/m] (0: none) and target.
    pub goal_k: Vec<f64>,
    pub goal_x: Vec<DVec3>,
    banded: Option<Banded>,
}

struct Banded {
    pair: Vec<isize>,
    slot: Vec<usize>,
    inside: Vec<usize>,
    diag: Vec<usize>,
    up: Vec<usize>,
}

const NS: usize = 4;
const W12: usize = 12;

impl Newton {
    pub fn new(s: &RodSystem, e_axial: f64) -> Self {
        let (sc, jc, pc) = (s.seg.len(), s.joint.len(), s.x.len());
        let c_part = sc + jc;
        let c_mid = sc + jc + pc;
        let nc = sc + jc + pc + sc;
        let mut e_con = Vec::new();
        let mut e_dof = Vec::new();
        let mut slices = [0; 9];
        let mut push = |k: usize, items: &mut dyn Iterator<Item = (usize, usize)>| {
            for (c, d) in items {
                e_con.push(c);
                e_dof.push(d);
            }
            slices[k + 1] = e_con.len();
        };
        push(0, &mut (0..sc).map(|i| (i, s.seg[i][0])));
        push(1, &mut (0..sc).map(|i| (i, s.seg[i][1])));
        push(2, &mut (0..sc).map(|i| (i, pc + i)));
        push(3, &mut (0..jc).map(|i| (sc + i, pc + s.joint[i][0])));
        push(4, &mut (0..jc).map(|i| (sc + i, pc + s.joint[i][1])));
        push(5, &mut (0..pc).map(|i| (c_part + i, i)));
        push(6, &mut (0..sc).map(|i| (c_mid + i, s.seg[i][0])));
        push(7, &mut (0..sc).map(|i| (c_mid + i, s.seg[i][1])));
        // Pairs of entries on the same degree of freedom.
        let mut order: Vec<usize> = (0..e_dof.len()).collect();
        order.sort_by_key(|&i| e_dof[i]);
        let (mut p1, mut p2) = (Vec::new(), Vec::new());
        let mut g = 0;
        while g < order.len() {
            let mut h = g;
            while h < order.len() && e_dof[order[h]] == e_dof[order[g]] {
                h += 1;
            }
            for &a in &order[g..h] {
                for &b in &order[g..h] {
                    p1.push(a);
                    p2.push(b);
                }
            }
            g = h;
        }
        let mut alpha = Vec::with_capacity(nc);
        for (k, sg) in s.seg.iter().enumerate() {
            let r = 0.5 * (s.radius[sg[0]] + s.radius[sg[1]]);
            let area = std::f64::consts::PI * r * r;
            let a = 1. / (s.l[k] * e_axial * area);
            alpha.push([a; 3]);
        }
        alpha.extend(s.alpha.iter().copied());
        alpha.extend(std::iter::repeat_n([1.; 3], pc + sc));
        let mut n = Self {
            s_count: sc,
            j_count: jc,
            p_count: pc,
            c_part,
            c_mid,
            nc,
            e_con,
            e_dof,
            slices,
            p1,
            p2,
            alpha,
            lam_s: vec![DVec3::ZERO; sc],
            w_eff: s.w.clone(),
            act_p: vec![false; pc],
            act_m: vec![false; sc],
            n_p: vec![DVec3::ZERO; pc],
            n_m: vec![DVec3::ZERO; sc],
            phi_p: vec![0.; pc],
            phi_m: vec![0.; sc],
            raw_p: vec![0.; pc],
            raw_m: vec![0.; sc],
            kappa: vec![0.; pc],
            lam_c: vec![0.; pc],
            cand: None,
            goal_k: vec![0.; pc],
            goal_x: vec![DVec3::ZERO; pc],
            banded: None,
        };
        n.setup_banded(s);
        n
    }

    /// Block tridiagonal when the system is unbranched chains only: pair j
    /// is (stretch j, bend j/j+1, contact of the particle starting j,
    /// contact of j's midpoint).
    fn setup_banded(&mut self, s: &RodSystem) {
        let (sc, jc, pc) = (self.s_count, self.j_count, self.p_count);
        if jc > 0 && !s.joint.iter().all(|j| j[1] == j[0] + 1) {
            return;
        }
        let mut pair = vec![-1isize; self.nc];
        let mut slot = vec![0usize; self.nc];
        for i in 0..sc {
            pair[i] = i as isize;
        }
        for (i, j) in s.joint.iter().enumerate() {
            pair[sc + i] = j[0] as isize;
            slot[sc + i] = 1;
        }
        let mut start_seg = vec![-1isize; pc];
        for (k, sg) in s.seg.iter().enumerate() {
            start_seg[sg[0]] = k as isize;
        }
        for i in 0..pc {
            pair[self.c_part + i] = start_seg[i];
            slot[self.c_part + i] = 2;
        }
        for i in 0..sc {
            pair[self.c_mid + i] = i as isize;
            slot[self.c_mid + i] = 3;
        }
        let (mut diag, mut up) = (Vec::new(), Vec::new());
        for e in 0..self.p1.len() {
            let (c1, c2) = (self.e_con[self.p1[e]], self.e_con[self.p2[e]]);
            let (a, b) = (pair[c1], pair[c2]);
            if a < 0 || b < 0 {
                continue;
            }
            if (a - b).abs() > 1 {
                return;
            }
            if a == b {
                diag.push(e);
            } else if b == a + 1 {
                up.push(e);
            }
        }
        let inside = (0..self.nc).filter(|&c| pair[c] >= 0).collect();
        self.banded = Some(Banded {
            pair,
            slot,
            inside,
            diag,
            up,
        });
    }

    /// Block Thomas algorithm on 12×12 blocks.
    fn solve_banded(&self, blocks: &[M3], alpha_t: &[[f64; 3]], rhs: &[DVec3]) -> Vec<DVec3> {
        let bd = self.banded.as_ref().expect("banded");
        let sc = self.s_count;
        let w = W12;
        let mut d = vec![0.; sc * w * w];
        let mut u = vec![0.; sc.saturating_sub(1).max(1) * w * w];
        let put = |m: &mut [f64], p: usize, s1: usize, s2: usize, blk: &M3| {
            for i in 0..3 {
                for j in 0..3 {
                    m[p * w * w + (s1 * 3 + i) * w + s2 * 3 + j] += blk[i][j];
                }
            }
        };
        for &e in &bd.diag {
            let (c1, c2) = (self.e_con[self.p1[e]], self.e_con[self.p2[e]]);
            put(
                &mut d,
                bd.pair[c1] as usize,
                bd.slot[c1],
                bd.slot[c2],
                &blocks[e],
            );
        }
        for &e in &bd.up {
            let (c1, c2) = (self.e_con[self.p1[e]], self.e_con[self.p2[e]]);
            put(
                &mut u,
                bd.pair[c1] as usize,
                bd.slot[c1],
                bd.slot[c2],
                &blocks[e],
            );
        }
        let mut a = vec![1.; sc * NS * 3];
        let mut r = vec![0.; sc * w];
        for &c in &bd.inside {
            let base = bd.pair[c] as usize * w + bd.slot[c] * 3;
            for k in 0..3 {
                a[base + k] = alpha_t[c][k];
                r[base + k] = rhs[c][k];
            }
        }
        for p in 0..sc {
            for k in 0..w {
                d[p * w * w + k * w + k] += a[p * w + k];
            }
        }
        let mut cm = vec![0.; sc * w * w];
        let mut dv = vec![0.; sc * w];
        for i in 0..sc {
            let mut m: Vec<f64> = d[i * w * w..(i + 1) * w * w].to_vec();
            let mut ri: Vec<f64> = r[i * w..(i + 1) * w].to_vec();
            if i > 0 {
                // Lᵀ = U[i−1]ᵀ: M = D − Uᵀ C, r = r − Uᵀ d.
                let ub = &u[(i - 1) * w * w..i * w * w];
                let cp = &cm[(i - 1) * w * w..i * w * w];
                let dp = &dv[(i - 1) * w..i * w];
                for row in 0..w {
                    for col in 0..w {
                        let mut v = 0.;
                        for k in 0..w {
                            v += ub[k * w + row] * cp[k * w + col];
                        }
                        m[row * w + col] -= v;
                    }
                    let mut v = 0.;
                    for k in 0..w {
                        v += ub[k * w + row] * dp[k];
                    }
                    ri[row] -= v;
                }
            }
            if i < sc - 1 {
                let mut rhs_m = vec![0.; w * (w + 1)];
                for row in 0..w {
                    for col in 0..w {
                        rhs_m[row * (w + 1) + col] = u[i * w * w + row * w + col];
                    }
                    rhs_m[row * (w + 1) + w] = ri[row];
                }
                solve_dense(&mut m, w, &mut rhs_m, w + 1);
                for row in 0..w {
                    for col in 0..w {
                        cm[i * w * w + row * w + col] = rhs_m[row * (w + 1) + col];
                    }
                    dv[i * w + row] = rhs_m[row * (w + 1) + w];
                }
            } else {
                solve_dense(&mut m, w, &mut ri, 1);
                dv[i * w..(i + 1) * w].copy_from_slice(&ri);
            }
        }
        let mut x = vec![0.; sc * w];
        x[(sc - 1) * w..].copy_from_slice(&dv[(sc - 1) * w..]);
        for i in (0..sc.saturating_sub(1)).rev() {
            for row in 0..w {
                let mut v = dv[i * w + row];
                for k in 0..w {
                    v -= cm[i * w * w + row * w + k] * x[(i + 1) * w + k];
                }
                x[i * w + row] = v;
            }
        }
        let mut out = vec![DVec3::ZERO; self.nc];
        for &c in &bd.inside {
            let base = bd.pair[c] as usize * w + bd.slot[c] * 3;
            out[c] = DVec3::new(x[base], x[base + 1], x[base + 2]);
        }
        out
    }

    /// The Jacobian blocks of all entries. Rotations are parametrised by a
    /// world rotation vector θ, dq = ½ θ q.
    fn blocks(&self, s: &RodSystem) -> Vec<M3> {
        let sl = self.slices;
        let mut b = vec![Z3; self.e_con.len()];
        for i in 0..self.s_count {
            let il = 1. / s.l[i];
            b[sl[0] + i] = eye(-il);
            b[sl[1] + i] = eye(il);
            let d = quat::d3(s.q[i]);
            b[sl[2] + i] = [[0., -d.z, d.y], [d.z, 0., -d.x], [-d.y, d.x, 0.]];
        }
        for (i, j) in s.joint.iter().enumerate() {
            let (l, r) = (left(quat::conj(s.q[j[0]])), right(s.q[j[1]]));
            let mut m = Z3;
            for a in 0..3 {
                for c in 0..3 {
                    m[a][c] = (0..4).map(|k| l[a + 1][k] * r[k][c + 1]).sum();
                }
            }
            b[sl[3] + i] = scale(&m, -0.5);
            b[sl[4] + i] = scale(&m, 0.5);
        }
        for i in 0..self.p_count {
            b[sl[5] + i] = row(self.n_p[i], if self.act_p[i] { 1. } else { 0. });
        }
        for i in 0..self.s_count {
            let h = row(self.n_m[i], if self.act_m[i] { 0.5 } else { 0. });
            b[sl[6] + i] = h;
            b[sl[7] + i] = h;
        }
        b
    }

    fn residual(&self, s: &RodSystem) -> (Vec<DVec3>, Vec<DVec3>) {
        let cs = (0..self.s_count)
            .map(|i| (s.x[s.seg[i][1]] - s.x[s.seg[i][0]]) / s.l[i] - quat::d3(s.q[i]))
            .collect();
        let cb = s
            .joint
            .iter()
            .zip(&s.omega0)
            .map(|(j, &o0)| {
                let om = quat::im(quat::mul(quat::conj(s.q[j[0]]), s.q[j[1]]));
                let (minus, plus) = (om - o0, om + o0);
                if plus.length_squared() < minus.length_squared() {
                    plus
                } else {
                    minus
                }
            })
            .collect();
        (cs, cb)
    }

    /// B W per entry; rotations with the geometric stiffness of the
    /// tension, W = w ddᵀ + w/(1 + wT)(I − ddᵀ).
    fn weighted(&self, s: &RodSystem, b: &[M3]) -> Vec<M3> {
        let pc = self.p_count;
        let mut bw: Vec<M3> = b
            .iter()
            .zip(&self.e_dof)
            .map(|(blk, &d)| {
                if d < pc {
                    scale(blk, self.w_eff[d])
                } else {
                    Z3
                }
            })
            .collect();
        for i in 0..pc {
            if self.kappa[i] <= 0. {
                continue;
            }
            let w = self.w_eff[i];
            let wt = 1. / (1. / w.max(1e-30) + self.kappa[i]);
            let wp = split_weight(self.n_p[i], w, wt);
            for e in 0..self.e_dof.len() {
                if self.e_dof[e] == i {
                    bw[e] = mm(&b[e], &wp);
                }
            }
        }
        let wrot: Vec<M3> = (0..self.s_count)
            .map(|k| {
                let d = quat::d3(s.q[k]);
                let w = 4. * s.wq[k];
                let t = (-self.lam_s[k].dot(d)).max(0.);
                split_weight(d, w, w / (1. + w * t))
            })
            .collect();
        for e in 0..self.e_dof.len() {
            if self.e_dof[e] >= pc {
                bw[e] = mm(&b[e], &wrot[self.e_dof[e] - pc]);
            }
        }
        bw
    }

    /// This step's contact distances and normals; [`Newton::step`] picks
    /// the active ones.
    pub fn set_contacts(&mut self, s: &RodSystem, c: &Contacts) {
        let cand_p: Vec<bool> = (0..self.p_count)
            .map(|i| c.phi_p[i].is_finite() && s.w[i] > 0.)
            .collect();
        let cand_m: Vec<bool> = (0..self.s_count)
            .map(|i| c.phi_m[i].is_finite() && s.w[s.seg[i][0]] + s.w[s.seg[i][1]] > 0.)
            .collect();
        self.n_p = c.n_p.clone();
        self.n_m = c.n_m.clone();
        self.raw_p = (0..self.p_count)
            .map(|i| if cand_p[i] { c.phi_p[i] } else { 0. })
            .collect();
        self.raw_m = (0..self.s_count)
            .map(|i| if cand_m[i] { c.phi_m[i] } else { 0. })
            .collect();
        for i in 0..self.p_count {
            self.act_p[i] &= cand_p[i];
        }
        for i in 0..self.s_count {
            let sg = s.seg[i];
            self.act_m[i] = self.act_m[i] && cand_m[i] && !self.act_p[sg[0]] && !self.act_p[sg[1]];
        }
        self.refresh_phi();
        self.cand = Some((cand_p, cand_m));
    }

    fn refresh_phi(&mut self) {
        for i in 0..self.p_count {
            self.phi_p[i] = if self.act_p[i] { self.raw_p[i] } else { 0. };
        }
        for i in 0..self.s_count {
            self.phi_m[i] = if self.act_m[i] { self.raw_m[i] } else { 0. };
        }
    }

    fn solve(&self, s: &RodSystem, cfg: &Settings, pred: &[DVec3]) -> (Vec<M3>, Vec<DVec3>) {
        let (sc, jc, pc) = (self.s_count, self.j_count, self.p_count);
        let b = self.blocks(s);
        let bw = self.weighted(s, &b);
        let blocks: Vec<M3> = self
            .p1
            .iter()
            .zip(&self.p2)
            .map(|(&i, &j)| mmt(&bw[i], &b[j]))
            .collect();
        let dt2 = cfg.dt * cfg.dt;
        let (cs, cb) = self.residual(s);
        let mut rhs = vec![DVec3::ZERO; self.nc];
        for i in 0..sc {
            let [a, bb] = s.seg[i];
            rhs[i] = -cs[i] - (pred[bb] - pred[a]) / s.l[i];
        }
        for i in 0..jc {
            rhs[sc + i] = -cb[i];
        }
        for i in 0..pc {
            if self.act_p[i] {
                rhs[self.c_part + i].x = -self.phi_p[i] - self.n_p[i].dot(pred[i]);
            }
        }
        for i in 0..sc {
            if self.act_m[i] {
                let [a, bb] = s.seg[i];
                rhs[self.c_mid + i].x = -self.phi_m[i] - 0.5 * self.n_m[i].dot(pred[a] + pred[bb]);
            }
        }
        let mut alpha_t: Vec<[f64; 3]> = self.alpha.iter().map(|a| a.map(|v| v / dt2)).collect();
        for i in 0..pc {
            if self.act_p[i] {
                alpha_t[self.c_part + i][0] = 0.;
            }
        }
        for i in 0..sc {
            if self.act_m[i] {
                alpha_t[self.c_mid + i][0] = 0.;
            }
        }
        let dlam = if self.banded.is_some() {
            self.solve_banded(&blocks, &alpha_t, &rhs)
        } else {
            // Only the rows that do something: inner constraints and row 0
            // of the active contacts, assembled directly.
            let mut keep: Vec<usize> = (0..3 * (sc + jc)).collect();
            keep.extend(
                (0..pc)
                    .filter(|&i| self.act_p[i])
                    .map(|i| 3 * (self.c_part + i)),
            );
            keep.extend(
                (0..sc)
                    .filter(|&i| self.act_m[i])
                    .map(|i| 3 * (self.c_mid + i)),
            );
            let m = keep.len();
            let mut lookup = vec![usize::MAX; 3 * self.nc];
            for (k, &r) in keep.iter().enumerate() {
                lookup[r] = k;
            }
            let mut a = vec![0.; m * m];
            for (e, blk) in blocks.iter().enumerate() {
                let (rb, cb) = (3 * self.e_con[self.p1[e]], 3 * self.e_con[self.p2[e]]);
                for i in 0..3 {
                    let rr = lookup[rb + i];
                    if rr == usize::MAX {
                        continue;
                    }
                    for j in 0..3 {
                        let cc = lookup[cb + j];
                        if cc != usize::MAX {
                            a[rr * m + cc] += blk[i][j];
                        }
                    }
                }
            }
            let mut rv = vec![0.; m];
            for (k, &r) in keep.iter().enumerate() {
                a[k * m + k] += alpha_t[r / 3][r % 3];
                rv[k] = rhs[r / 3][r % 3];
            }
            solve_dense(&mut a, m, &mut rv, 1);
            let mut out = vec![DVec3::ZERO; self.nc];
            for (k, &r) in keep.iter().enumerate() {
                out[r / 3][r % 3] = rv[k];
            }
            out
        };
        (bw, dlam)
    }

    /// W Jᵀ Δλ, per degree of freedom (particles, then segments).
    fn spread(&self, bw: &[M3], dlam: &[DVec3]) -> Vec<DVec3> {
        let mut out = vec![DVec3::ZERO; self.p_count + self.s_count];
        for e in 0..self.e_con.len() {
            let (m, l) = (&bw[e], dlam[self.e_con[e]]);
            out[self.e_dof[e]] += DVec3::new(
                m[0][0] * l.x + m[1][0] * l.y + m[2][0] * l.z,
                m[0][1] * l.x + m[1][1] * l.y + m[2][1] * l.z,
                m[0][2] * l.x + m[1][2] * l.y + m[2][2] * l.z,
            );
        }
        out
    }

    /// One proximal Newton step: (Δx, θ), unscaled.
    pub fn step(
        &mut self,
        s: &RodSystem,
        cfg: &mut Settings,
    ) -> std::result::Result<(Vec<DVec3>, Vec<DVec3>), Aborted> {
        let pc = self.p_count;
        let dt2 = cfg.dt * cfg.dt;
        let mut pred = vec![DVec3::ZERO; pc];
        for i in 0..pc {
            let free = s.w[i] > 0.;
            let kappa = dt2 * self.goal_k[i];
            self.w_eff[i] = if free {
                1. / (1. / s.w[i].max(1e-30) + kappa)
            } else {
                0.
            };
            let ratio = if free {
                self.w_eff[i] / s.w[i].max(1e-30)
            } else {
                0.
            };
            pred[i] =
                ratio * dt2 * cfg.gravity + (self.w_eff[i] * kappa) * (self.goal_x[i] - s.x[i]);
        }
        let has_contacts = self
            .cand
            .as_ref()
            .is_some_and(|(p, m)| p.iter().any(|&v| v) || m.iter().any(|&v| v));
        let mut seen: BTreeSet<(Vec<bool>, Vec<bool>)> = BTreeSet::new();
        let mut result = None;
        let mut rounds = 0;
        let mut broke = false;
        for round in 0..10 {
            rounds = round;
            if self.banded.is_none()
                && let Some(p) = cfg.poll.as_mut()
                && !p()
            {
                return Err(Aborted);
            }
            let (bw, dlam) = self.solve(s, cfg, &pred);
            if !has_contacts {
                result = Some((bw, dlam));
                broke = true;
                break;
            }
            let trial = self.spread(&bw, &dlam);
            let (cand_p, cand_m) = self.cand.clone().unwrap_or_default();
            let dxt: Vec<DVec3> = (0..pc).map(|i| trial[i] + pred[i]).collect();
            let mut changed = false;
            let mut new_p = self.act_p.clone();
            for i in 0..pc {
                let gap = self.raw_p[i] + self.n_p[i].dot(dxt[i]);
                let add = cand_p[i] && !self.act_p[i] && gap < -1e-9;
                let drop = self.act_p[i] && dlam[self.c_part + i].x < 0.;
                if add || drop {
                    changed = true;
                }
                new_p[i] = (self.act_p[i] || add) && !drop;
            }
            let mut new_m = self.act_m.clone();
            for i in 0..self.s_count {
                let [a, b] = s.seg[i];
                let gap = self.raw_m[i] + 0.5 * self.n_m[i].dot(dxt[a] + dxt[b]);
                let add = cand_m[i] && !self.act_m[i] && gap < -1e-9;
                let drop = self.act_m[i] && dlam[self.c_mid + i].x < 0.;
                if add || drop {
                    changed = true;
                }
                new_m[i] = (self.act_m[i] || add) && !drop;
            }
            if !changed {
                result = Some((bw, dlam));
                broke = true;
                break;
            }
            for i in 0..self.s_count {
                let [a, b] = s.seg[i];
                new_m[i] = new_m[i] && !new_p[a] && !new_p[b];
            }
            self.act_p = new_p;
            self.act_m = new_m;
            self.refresh_phi();
            if !seen.insert((self.act_p.clone(), self.act_m.clone())) {
                broke = true;
                break;
            }
        }
        if !broke || (has_contacts && rounds > 0) || result.is_none() {
            result = Some(self.solve(s, cfg, &pred));
        }
        let (bw, dlam) = result.expect("solved");
        self.lam_s = dlam[..self.s_count].to_vec();
        self.lam_c = (0..pc)
            .map(|i| {
                if self.act_p[i] {
                    dlam[self.c_part + i].x
                } else {
                    0.
                }
            })
            .collect();
        let d_all = self.spread(&bw, &dlam);
        let dx: Vec<DVec3> = (0..pc).map(|i| d_all[i] + pred[i]).collect();
        let theta = d_all[pc..].to_vec();
        if cfg.friction > 0. && self.act_p.iter().any(|&a| a) {
            for i in 0..pc {
                let n = self.n_p[i];
                let tang = dx[i] - dx[i].dot(n) * n;
                let slip = tang.length().max(0.1 * s.radius[i]);
                self.kappa[i] = if self.act_p[i] {
                    cfg.friction * self.lam_c[i].max(0.) / slip
                } else {
                    0.
                };
            }
        } else {
            self.kappa.iter_mut().for_each(|k| *k = 0.);
        }
        Ok((dx, theta))
    }

    /// Steps until converged. `contact` returns the contacts of a pose;
    /// without it the solver runs without collision.
    pub fn relax(
        &mut self,
        s: &mut RodSystem,
        cfg: &mut Settings,
        mut contact: Option<&mut dyn FnMut(&RodSystem) -> Contacts>,
    ) -> std::result::Result<Outcome, Aborted> {
        let r_ref = s.radius.iter().copied().fold(f64::INFINITY, f64::min);
        let mean_l = s.l.iter().sum::<f64>() / s.l.len().max(1) as f64;
        let free_cap = cfg.free_limit * mean_l;
        let mut residual = f64::INFINITY;
        let dt_start = cfg.dt;
        let mut history: Vec<f64> = Vec::new();
        for it in 1..=cfg.max_steps {
            if it % 25 == 0
                && let Some(p) = cfg.poll.as_mut()
                && !p()
            {
                cfg.dt = dt_start;
                return Err(Aborted);
            }
            let mut clear = None;
            if let Some(f) = contact.as_mut() {
                let c = f(s);
                self.set_contacts(s, &c);
                clear = Some(
                    c.phi_p
                        .iter()
                        .map(|&v| v.min(free_cap))
                        .collect::<Vec<f64>>(),
                );
            }
            let (dx, theta) = match self.step(s, cfg) {
                Ok(v) => v,
                Err(a) => {
                    cfg.dt = dt_start;
                    return Err(a);
                }
            };
            let dist: Vec<f64> = dx.iter().map(|v| v.length()).collect();
            residual = dist.iter().copied().fold(0., f64::max);
            match (contact.as_mut(), clear) {
                (Some(f), Some(clear)) => {
                    // Per particle: a free one as far as its gap, a touching
                    // one at most step_limit radii.
                    let fs: Vec<f64> = (0..dx.len())
                        .map(|i| {
                            let limit = (cfg.step_limit * s.radius[i]).max(0.8 * clear[i]);
                            (limit / dist[i].max(1e-30)).min(1.)
                        })
                        .collect();
                    for i in 0..dx.len() {
                        s.x[i] += dx[i] * fs[i];
                    }
                    for k in 0..s.seg.len() {
                        let f = 0.5 * (fs[s.seg[k][0]] + fs[s.seg[k][1]]);
                        s.q[k] = quat::rotate_by(s.q[k], theta[k] * f);
                    }
                    // Whatever still penetrates is pushed out.
                    let c = f(s);
                    for i in 0..s.x.len() {
                        if c.phi_p[i] < 0. && s.w[i] > 0. {
                            s.x[i] -= c.phi_p[i] * c.n_p[i];
                        }
                    }
                }
                _ => {
                    let sc = (free_cap / residual.max(1e-30)).min(1.);
                    for i in 0..dx.len() {
                        s.x[i] += sc * dx[i];
                    }
                    for k in 0..s.seg.len() {
                        s.q[k] = quat::rotate_by(s.q[k], sc * theta[k]);
                    }
                }
            }
            let tol = if contact.is_some() {
                cfg.tol_contact
            } else {
                cfg.tol
            };
            if residual < tol * r_ref {
                cfg.dt = dt_start;
                return Ok(Outcome {
                    steps: it,
                    converged: true,
                    residual,
                });
            }
            history.push(residual);
            if contact.is_some()
                && history.len() >= 6
                && cfg.dt > 0.02
                && residual > 0.7 * history[history.len() - 6]
            {
                self.lam_s.iter_mut().for_each(|l| *l *= 0.25);
                cfg.dt *= 0.5;
                history.clear();
            }
        }
        cfg.dt = dt_start;
        Ok(Outcome {
            steps: cfg.max_steps,
            converged: false,
            residual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cable_sim_rod::{BuildSettings, build};

    #[test]
    fn dense_solve_inverts() {
        let mut a = vec![4., 1., 0., 1., 3., 1., 0., 1., 2.];
        let mut b = vec![1., 2., 3.];
        solve_dense(&mut a, 3, &mut b, 1);
        let x = b;
        let back = [4. * x[0] + x[1], x[0] + 3. * x[1] + x[2], x[1] + 2. * x[2]];
        assert!(
            (back[0] - 1.).abs() < 1e-12
                && (back[1] - 2.).abs() < 1e-12
                && (back[2] - 3.).abs() < 1e-12
        );
    }

    #[test]
    fn a_cable_pinned_at_both_ends_sags_and_settles() {
        let pts: Vec<DVec3> = (0..=20)
            .map(|i| DVec3::new(0.5 * i as f64 / 20., 0., 0.))
            .collect();
        let mut s = build(&[pts], &[vec![0.003; 21]], &BuildSettings::default()).unwrap();
        for i in [0, 1, 19, 20] {
            s.pin_particle(i);
        }
        s.pin_segment(0);
        s.pin_segment(19);
        let mut cfg = Settings::default();
        let mut n = Newton::new(&s, cfg.axial_factor * 40e6);
        let out = n.relax(&mut s, &mut cfg, None).unwrap();
        assert!(out.converged, "{out:?}");
        assert!(s.x[10].y < -1e-4, "it sags: {}", s.x[10].y);
        let stretched: f64 = s
            .seg
            .iter()
            .zip(&s.l)
            .map(|(g, l)| ((s.x[g[1]] - s.x[g[0]]).length() / l - 1.).abs())
            .fold(0., f64::max);
        assert!(stretched < 1e-3, "{stretched}");
    }
}

/// Parity dump against the kit's Python: writes the relaxed poses of three
/// scenes to `$OPERANDI_PARITY_OUT`. Run with `-- --ignored`.
#[cfg(test)]
mod parity {
    use super::*;
    use crate::cable_sim_rod::{BuildSettings, build};

    fn dump(s: &RodSystem, out: &Outcome) -> String {
        let xs: Vec<String> =
            s.x.iter()
                .map(|p| format!("[{:e},{:e},{:e}]", p.x, p.y, p.z))
                .collect();
        format!("{{\"steps\":{},\"x\":[{}]}}", out.steps, xs.join(","))
    }

    #[test]
    #[ignore = "writes a parity dump; needs OPERANDI_PARITY_OUT"]
    fn parity_dump() {
        let path = std::env::var("OPERANDI_PARITY_OUT").expect("OPERANDI_PARITY_OUT");
        let mut cases = Vec::new();
        // 1: a sagging cable pinned and clamped at both ends (banded).
        let pts: Vec<DVec3> = (0..=20)
            .map(|i| DVec3::new(0.5 * i as f64 / 20., 0., 0.02 * (i as f64 * 0.7).sin()))
            .collect();
        let mut s = build(&[pts], &[vec![0.003; 21]], &BuildSettings::default()).unwrap();
        for i in [0, 20] {
            s.pin_particle(i);
        }
        s.pin_segment(0);
        let mut cfg = Settings::default();
        let mut n = Newton::new(&s, cfg.axial_factor * 40e6);
        let o = n.relax(&mut s, &mut cfg, None).unwrap();
        cases.push(dump(&s, &o));
        // 2: a Y of three cables meeting at a junction (dense).
        let a: Vec<DVec3> = (0..=12)
            .map(|i| DVec3::new(-0.3 + 0.3 * i as f64 / 12., 0., 0.))
            .collect();
        let b: Vec<DVec3> = (0..=12)
            .map(|i| DVec3::new(0.3 * i as f64 / 12., 0., 0.01 * i as f64 / 12.))
            .collect();
        let c: Vec<DVec3> = (0..=12)
            .map(|i| DVec3::new(0., 0., 0.3 * i as f64 / 12.))
            .collect();
        let bs = BuildSettings {
            preset: (PRESET_STRAND.0, PRESET_STRAND.1, PRESET_STRAND.2),
            ..Default::default()
        };
        let mut s = build(
            &[a, b, c],
            &[vec![0.002; 13], vec![0.002; 13], vec![0.002; 13]],
            &bs,
        )
        .unwrap();
        let ends: Vec<usize> = s.rods.iter().flat_map(|r| [r[0], r[r.len() - 1]]).collect();
        let far = |p: DVec3| p.length() > 0.29;
        for &e in &ends {
            if far(s.x[e]) {
                s.pin_particle(e);
            }
        }
        let mut cfg = Settings::default();
        let mut n = Newton::new(&s, cfg.axial_factor * 60e6);
        let o = n.relax(&mut s, &mut cfg, None).unwrap();
        cases.push(dump(&s, &o));
        // 3: a cable pinned at one end, draped on a floor at y = −0.05.
        let pts: Vec<DVec3> = (0..=24)
            .map(|i| DVec3::new(0.4 * i as f64 / 24., 0., 0.))
            .collect();
        let mut s = build(&[pts], &[vec![0.003; 25]], &BuildSettings::default()).unwrap();
        s.pin_particle(0);
        let mut cfg = Settings::default();
        let mut n = Newton::new(&s, cfg.axial_factor * 40e6);
        let mut floor = |s: &RodSystem| {
            let phi_p: Vec<f64> =
                s.x.iter()
                    .zip(&s.radius)
                    .map(|(p, r)| p.y + 0.05 - r)
                    .collect();
            let phi_m = s
                .seg
                .iter()
                .map(|g| {
                    0.5 * (s.x[g[0]].y + s.x[g[1]].y) + 0.05
                        - 0.5 * (s.radius[g[0]] + s.radius[g[1]])
                })
                .collect();
            Contacts {
                n_p: vec![DVec3::Y; s.x.len()],
                phi_p,
                phi_m,
                n_m: vec![DVec3::Y; s.seg.len()],
            }
        };
        let o = n.relax(&mut s, &mut cfg, Some(&mut floor)).unwrap();
        cases.push(dump(&s, &o));
        std::fs::write(path, format!("[{}]", cases.join(","))).unwrap();
    }

    const PRESET_STRAND: (f64, f64, f64) = (60e6, 2800., 0.4);
}
