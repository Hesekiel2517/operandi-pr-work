// Index loops over parallel arrays, as in the kit.
#![allow(clippy::needless_range_loop)]
//! Cable Sim's bake loop, its cache and playback.
//!
//! Ported from qkCableKit `libs/qkcable/driver.py`, `cacheio.py` and
//! `growth.py` (MIT, Copyright (c) 2026 Leonard Billeke; notice in
//! `docs/licenses/qkcablekit/LICENSE`). The kit writes its cache to a file
//! next to the scene; Operandi keeps it in the op's saved values, so a
//! scene carries its bake (the maintainer's call for this port).
use crate::cable_sim_newton::{Aborted, Contacts, Newton, Outcome, Settings};
use crate::cable_sim_rod::{Q, RodSystem, quat};
use crate::cable_sim_scene::ColliderScene;
use base64::Engine as _;
use glam::DVec3;
use serde::{Deserialize, Serialize};

type Ignore = Option<Vec<Option<Vec<bool>>>>;

/// What the bake needs besides the rod system.
pub struct BakeInput<'a> {
    pub samples: usize,
    pub forward: bool,
    pub rest: usize,
    pub scene: Option<&'a mut ColliderScene>,
    pub ignore_p: Ignore,
    pub ignore_m: Ignore,
    /// Places the pins at fractional sample k.
    pub pose: &'a mut dyn FnMut(&mut RodSystem, f64),
    /// The Goal morph, if the curves carry one.
    pub goal: Option<Goal<'a>>,
    /// Called after the settling and after every sample with (done,
    /// total); false stops the bake.
    pub progress: Option<&'a mut dyn FnMut(usize, usize) -> bool>,
}

/// The Goal morph's soft springs: they pull the cable towards the drawn
/// shape plus the morph offset, strongest at the end of the range farther
/// from the Rest Frame, and fade out towards the other end.
pub struct Goal<'a> {
    /// Target position per particle at fractional sample k.
    pub target: &'a dyn Fn(f64) -> Vec<DVec3>,
    /// The particles the morph moves.
    pub mask: Vec<bool>,
    pub strength: f64,
    /// Fraction of the range over which the springs fade out.
    pub fade: f64,
    /// The sample the goal acts at (0 or N).
    pub end_index: usize,
    /// Hold keeps the springs on while storing; Hint lets go of them first,
    /// so the cable stays in the chosen fold by physics alone.
    pub hold: bool,
}

/// Sets the goal springs for fractional sample `kf` (off when `on` is
/// false). At full strength an offset of one radius pulls with ten times
/// the particle's weight.
fn set_goal(
    nw: &mut Newton,
    s: &RodSystem,
    goal: Option<&Goal>,
    on: bool,
    scale: f64,
    kf: f64,
    n: usize,
) {
    let Some(g) = goal.filter(|_| on) else {
        nw.goal_k.fill(0.);
        return;
    };
    let far = (kf - g.end_index as f64).abs() / n.max(1) as f64;
    let fade = g.fade.max(1e-6);
    let u = ((fade - far) / fade).clamp(0., 1.);
    let a = g.strength * scale * u * u * (3. - 2. * u);
    for i in 0..s.x.len() {
        nw.goal_k[i] = if g.mask[i] {
            a * 10. * s.mass[i] * 9.81 / s.radius[i]
        } else {
            0.
        };
    }
    nw.goal_x = (g.target)(kf);
}

/// Poses (per sample, per particle), frames (per sample, per segment) and
/// notes.
pub type Baked = (Vec<Vec<DVec3>>, Vec<Vec<Q>>, Vec<String>);

fn relax(
    nw: &mut Newton,
    s: &mut RodSystem,
    cfg: &mut Settings,
    scene: &mut Option<&mut ColliderScene>,
    ip: &Ignore,
    im: &Ignore,
) -> Result<Outcome, Aborted> {
    match scene.as_deref_mut() {
        Some(sc) => {
            let mut f =
                |s: &RodSystem| -> Contacts { sc.rod_contacts(s, ip.as_deref(), im.as_deref()) };
            nw.relax(s, cfg, Some(&mut f))
        }
        None => nw.relax(s, cfg, None),
    }
}

/// Bakes samples 0..=N. The cable is drawn at sample `rest`; the bake
/// settles there first, then marches. Forward: back to sample 0 unstored,
/// then 0..N stored in one pass. Otherwise from the rest sample to both
/// sides, stored directly. With a goal: first to the goal's end with the
/// springs on (unstored), let go there unless the goal holds, then store
/// the whole range from there. `Ok(None)` when aborted.
pub fn bake(
    s: &mut RodSystem,
    e_axial: f64,
    cfg: &mut Settings,
    input: BakeInput,
) -> crate::Result<Option<Baked>> {
    let BakeInput {
        samples: n,
        forward,
        rest,
        mut scene,
        ignore_p,
        ignore_m,
        pose,
        goal,
        mut progress,
    } = input;
    let mut nw = Newton::new(s, e_axial);
    let kr = rest.min(n);
    if scene.as_ref().is_some_and(|sc| !sc.colliders.is_empty()) {
        cfg.collide = true;
    } else {
        scene = None;
    }
    let r_min = s.radius.iter().copied().fold(f64::INFINITY, f64::min);
    let mut notes = Vec::new();
    let p = s.x.len();
    let mut poses = vec![vec![DVec3::ZERO; p]; n + 1];
    let mut frames = vec![vec![[1., 0., 0., 0.]; s.seg.len()]; n + 1];

    // Does the drawing cut through a collider? Distances are unsigned: a
    // particle that starts on the wrong side of a wall would stay there.
    pose(s, kr as f64);
    if let Some(sc) = scene.as_deref_mut() {
        sc.set_pose(kr as f64);
        let (_phi, n_p, d_p) = sc.contacts(&s.x, &s.radius, ignore_p.as_deref());
        let which = sc.which.clone();
        let hit: Vec<usize> = (0..s.seg.len())
            .filter(|&j| {
                let [a, b] = s.seg[j];
                let both = d_p[a].is_finite() && d_p[b].is_finite() && which[a] == which[b];
                let opposed = n_p[a].dot(n_p[b]) < -0.5;
                let across = n_p[a].dot(s.x[b] - s.x[a]).abs();
                let through = (d_p[a] + d_p[b] - across).abs() < 0.25 * (d_p[a] + d_p[b]) + 1e-9;
                both && opposed && through
            })
            .collect();
        if let Some(&j) = hit.first() {
            let [a, b] = s.seg[j];
            let mid = 0.5 * (s.x[a] + s.x[b]) * 1e3;
            return Err(format!(
                "The drawn curve passes through '{}' at ({:.0}, {:.0}, {:.0}) mm ({} segment(s)). \
                 Draw the curve outside of the geometry: only its ends may reach into their pin parts.",
                sc.colliders[which[a].max(0) as usize].name,
                mid.x,
                mid.y,
                mid.z,
                hit.len()
            ));
        }
    }

    // Settle in the drawn pose before anything is recorded.
    let mut goal_on = goal.is_some();
    let mut goal_scale = 1.;
    set_goal(&mut nw, s, goal.as_ref(), goal_on, goal_scale, kr as f64, n);
    let keep = cfg.max_steps;
    cfg.max_steps = keep.max(3000);
    let settled = relax(&mut nw, s, cfg, &mut scene, &ignore_p, &ignore_m);
    cfg.max_steps = keep;
    let Ok(res) = settled else {
        return Ok(None);
    };
    let drift =
        s.x.iter()
            .zip(&s.x_rest)
            .map(|(a, b)| (*a - *b).length())
            .fold(0., f64::max);
    if !res.converged {
        notes.push(format!(
            "Settling did not converge (residual {:.2e} m)",
            res.residual
        ));
    }
    if drift > 5. * r_min {
        notes.push(format!(
            "In the drawn pose the cable sags up to {:.0} mm away from the drawing (gravity{}).",
            1e3 * drift,
            if scene.is_some() {
                ""
            } else {
                ", no collision"
            }
        ));
    }
    let settled = (s.x.clone(), s.q.clone(), nw.lam_s.clone());

    // The runs: (samples, store?, restore the settled state first?, goal run?).
    type Run = (Vec<usize>, bool, bool, bool);
    let runs: Vec<Run> = if let Some(g) = goal.as_ref() {
        let ge = g.end_index.min(n);
        let to_goal: Vec<usize> = if ge >= kr {
            (kr..=ge).collect()
        } else {
            (ge..=kr).rev().collect()
        };
        let other = if ge == 0 { n } else { 0 };
        let back: Vec<usize> = if other >= ge {
            (ge..=other).collect()
        } else {
            (other..=ge).rev().collect()
        };
        vec![(to_goal, false, false, true), (back, true, false, false)]
    } else if forward {
        let mut r = Vec::new();
        if kr > 0 {
            r.push(((0..=kr).rev().collect(), false, false, false));
        }
        r.push(((0..=n).collect(), true, false, false));
        r
    } else {
        vec![
            ((0..=kr).rev().collect(), true, false, false),
            ((kr..=n).collect(), true, true, false),
        ]
    };
    let total = runs.iter().map(|r| r.0.len()).sum::<usize>() + 1;
    let mut done = 0;
    let mut tick = |progress: &mut Option<&mut dyn FnMut(usize, usize) -> bool>| {
        done += 1;
        progress.as_mut().is_none_or(|p| p(done, total))
    };
    if !tick(&mut progress) {
        return Ok(None);
    }
    let mut k_now = kr as f64;
    for (seq, store, restore, goal_run) in runs {
        if restore {
            s.x.clone_from(&settled.0);
            s.q.clone_from(&settled.1);
            nw.lam_s.clone_from(&settled.2);
            k_now = kr as f64;
        }
        for k in seq {
            // Substeps for fast motion: no pin and no collider moves farther
            // than `substep` radii per substep, or a wall could jump a particle.
            let kf = k as f64;
            let mut m = 1;
            if let Some(sc) = scene.as_deref()
                && kf != k_now
            {
                let before = s.x.clone();
                pose(s, kf);
                let jump =
                    s.x.iter()
                        .zip(&before)
                        .map(|(a, b)| (*a - *b).length())
                        .fold(0., f64::max);
                s.x = before;
                let jump = jump.max(sc.motion_between(k_now, kf));
                m = ((jump / (cfg.substep * r_min)).ceil().max(1.) as usize).min(50);
            }
            let mut res = None;
            for i in 1..=m {
                if let Some(p) = cfg.poll.as_mut()
                    && !p()
                {
                    return Ok(None);
                }
                let kk = k_now + (kf - k_now) * i as f64 / m as f64;
                let mut touching = None;
                if let Some(sc) = scene.as_deref_mut() {
                    let (phi, _, _) = sc.contacts(&s.x, &s.radius, ignore_p.as_deref());
                    let t: Vec<bool> = (0..p)
                        .map(|i| phi[i] < 0.25 * r_min && s.w[i] > 0.)
                        .collect();
                    touching = Some((t, sc.which.clone()));
                }
                pose(s, kk);
                if let Some(sc) = scene.as_deref_mut() {
                    sc.set_pose(kk);
                    if let Some((t, which)) = &touching
                        && t.iter().any(|&v| v)
                    {
                        sc.carry(&mut s.x, which, t);
                    }
                }
                set_goal(&mut nw, s, goal.as_ref(), goal_on, goal_scale, kk, n);
                match relax(&mut nw, s, cfg, &mut scene, &ignore_p, &ignore_m) {
                    Ok(r) => res = Some(r),
                    Err(Aborted) => return Ok(None),
                }
            }
            k_now = kf;
            if let Some(r) = res
                && !r.converged
            {
                notes.push(format!(
                    "Sample {} % did not converge (residual {:.2e} m)",
                    (100. * kf / n.max(1) as f64).round(),
                    r.residual
                ));
            }
            if store {
                poses[k].clone_from(&s.x);
                frames[k].clone_from(&s.q);
            }
            if !tick(&mut progress) {
                return Ok(None);
            }
        }
        if goal_run && goal.as_ref().is_some_and(|g| !g.hold) {
            // Hint: let go of the springs in ten stages, each until
            // convergence. The cable stays in the chosen fold, held only by
            // the physics.
            for stage in (0..=9).rev() {
                goal_scale = stage as f64 / 10.;
                set_goal(&mut nw, s, goal.as_ref(), goal_on, goal_scale, k_now, n);
                if relax(&mut nw, s, cfg, &mut scene, &ignore_p, &ignore_m).is_err() {
                    return Ok(None);
                }
            }
            goal_on = false;
        }
    }
    Ok(Some((poses, frames, notes)))
}

/// A bake as the op keeps it: topology and every pose, in the cable
/// item's local space. Floats are stored as little-endian f32 in base64.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimCache {
    pub version: u32,
    /// Per rod: particle indices in order.
    pub rods: Vec<Vec<u32>>,
    /// Per rod: the curve it comes from (index among the curves the op
    /// reads, in mesh order), and how many curves there were.
    pub sources: Vec<u32>,
    pub n_sources: u32,
    /// Scene seconds per sample.
    pub times: Vec<f64>,
    pub particles: u32,
    pub segments: u32,
    /// P radii.
    pub radius: String,
    /// N × P × 3.
    pub poses: String,
    /// N × S × 4 (w, x, y, z), local frames.
    pub frames: String,
    pub notes: String,
}

pub const CACHE_VERSION: u32 = 1;

fn pack(values: impl Iterator<Item = f64>) -> String {
    let bytes: Vec<u8> = values.flat_map(|v| (v as f32).to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
fn unpack(text: &str, count: usize) -> crate::Result<Vec<f64>> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|e| format!("Cable Sim cache: {e}"))?;
    if bytes.len() != 4 * count {
        return Err("Cable Sim cache: wrong size".into());
    }
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c) as f64)
        .collect())
}

/// The cache, unpacked for playback.
pub struct Playback {
    pub rods: Vec<Vec<usize>>,
    pub sources: Vec<usize>,
    pub n_sources: usize,
    pub times: Vec<f64>,
    pub radius: Vec<f64>,
    pub poses: Vec<Vec<DVec3>>,
    pub frames: Vec<Vec<Q>>,
}

impl SimCache {
    #[allow(clippy::too_many_arguments)]
    pub fn pack(
        rods: &[Vec<usize>],
        sources: Vec<u32>,
        n_sources: u32,
        times: Vec<f64>,
        radius: &[f64],
        poses: &[Vec<DVec3>],
        frames: &[Vec<Q>],
        notes: String,
    ) -> Self {
        Self {
            version: CACHE_VERSION,
            rods: rods
                .iter()
                .map(|r| r.iter().map(|&i| i as u32).collect())
                .collect(),
            sources,
            n_sources,
            times,
            particles: radius.len() as u32,
            segments: frames.first().map_or(0, Vec::len) as u32,
            radius: pack(radius.iter().copied()),
            poses: pack(poses.iter().flatten().flat_map(|p| p.to_array())),
            frames: pack(frames.iter().flatten().flat_map(|q| *q)),
            notes,
        }
    }

    pub fn unpack(&self) -> crate::Result<Playback> {
        let (p, s, n) = (
            self.particles as usize,
            self.segments as usize,
            self.times.len(),
        );
        if n == 0 || self.rods.iter().flatten().any(|&i| i as usize >= p) {
            return Err("Cable Sim cache: damaged".into());
        }
        let radius = unpack(&self.radius, p)?;
        let flat = unpack(&self.poses, n * p * 3)?;
        let poses = flat
            .chunks_exact(p * 3)
            .map(|k| {
                k.as_chunks::<3>()
                    .0
                    .iter()
                    .map(|c| DVec3::new(c[0], c[1], c[2]))
                    .collect()
            })
            .collect();
        let flat = unpack(&self.frames, n * s * 4)?;
        let frames = flat
            .chunks_exact((s * 4).max(1))
            .take(n)
            .map(|k| {
                k.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|c| [c[0], c[1], c[2], c[3]])
                    .collect()
            })
            .collect();
        Ok(Playback {
            rods: self
                .rods
                .iter()
                .map(|r| r.iter().map(|&i| i as usize).collect())
                .collect(),
            sources: self.sources.iter().map(|&i| i as usize).collect(),
            n_sources: self.n_sources as usize,
            times: self.times.clone(),
            radius,
            poses,
            frames,
        })
    }
}

/// Outside the baked range: hold, loop or ping-pong.
pub const HOLD: u32 = 0;
pub const LOOP: u32 = 1;
pub const PINGPONG: u32 = 2;

/// Maps a scene time outside [start, end] into it (start may follow end).
pub fn wrap_time(t: f64, t_start: f64, t_end: f64, before: u32, after: u32) -> f64 {
    let (lo, hi) = (t_start.min(t_end), t_start.max(t_end));
    let span = hi - lo;
    if span <= 0. || (lo..=hi).contains(&t) {
        return t;
    }
    let mode = if (t < lo) == (t_start <= t_end) {
        before
    } else {
        after
    };
    if mode == HOLD {
        return t.clamp(lo, hi);
    }
    let period = if mode == PINGPONG { 2. * span } else { span };
    let mut u = (t - lo).rem_euclid(period);
    if mode == PINGPONG && u > span {
        u = 2. * span - u;
    }
    lo + u
}

impl Playback {
    /// Progress at scene time t, from the times per sample (rising or
    /// falling).
    pub fn progress_at(&self, t: f64) -> f64 {
        let n = self.times.len();
        if n < 2 {
            return 0.;
        }
        let p: Vec<f64> = (0..n).map(|k| k as f64 / (n - 1) as f64).collect();
        let (times, p): (Vec<f64>, Vec<f64>) = if self.times[n - 1] < self.times[0] {
            (
                self.times.iter().rev().copied().collect(),
                p.into_iter().rev().collect(),
            )
        } else {
            (self.times.clone(), p)
        };
        if t <= times[0] {
            return p[0];
        }
        if t >= times[n - 1] {
            return p[n - 1];
        }
        let i = times.partition_point(|&v| v <= t).clamp(1, n - 1);
        let (a, b) = (times[i - 1], times[i]);
        let u = if b > a { (t - a) / (b - a) } else { 0. };
        p[i - 1] + u * (p[i] - p[i - 1])
    }

    /// Particle positions at progress p: Catmull-Rom across the samples,
    /// linear at the ends.
    pub fn interpolate(&self, p: f64) -> Vec<DVec3> {
        let n = self.poses.len() - 1;
        if n == 0 {
            return self.poses[0].clone();
        }
        let f = p.clamp(0., 1.) * n as f64;
        let k = (f as usize).min(n - 1);
        let u = f - k as f64;
        let (x1, x2) = (&self.poses[k], &self.poses[k + 1]);
        if k == 0 || k + 2 > n {
            return x1.iter().zip(x2).map(|(a, b)| *a + u * (*b - *a)).collect();
        }
        let (x0, x3) = (&self.poses[k - 1], &self.poses[k + 2]);
        (0..x1.len())
            .map(|i| catmull(x0[i], x1[i], x2[i], x3[i], u))
            .collect()
    }

    /// Radius per rod point; at a junction each rod takes its neighbour's.
    pub fn rod_radii(&self) -> Vec<Vec<f64>> {
        let mut count = vec![0usize; self.radius.len()];
        for r in &self.rods {
            for &i in r {
                count[i] += 1;
            }
        }
        self.rods
            .iter()
            .map(|ids| {
                let mut rad: Vec<f64> = ids.iter().map(|&i| self.radius[i]).collect();
                let n = ids.len();
                if n > 1 {
                    if count[ids[0]] > 1 {
                        rad[0] = rad[1];
                    }
                    if count[ids[n - 1]] > 1 {
                        rad[n - 1] = rad[n - 2];
                    }
                }
                rad
            })
            .collect()
    }

    /// (positions, radii) per rod, `detail` pieces per segment.
    pub fn polylines(&self, x: &[DVec3], detail: usize) -> Vec<(Vec<DVec3>, Vec<f64>)> {
        self.rods
            .iter()
            .zip(self.rod_radii())
            .map(|(ids, rad)| {
                let pts: Vec<DVec3> = ids.iter().map(|&i| x[i]).collect();
                refine(&pts, &rad, detail)
            })
            .collect()
    }

    fn frames_at(&self, p: f64) -> Vec<Q> {
        let n = self.frames.len() - 1;
        if n == 0 {
            return self.frames[0].iter().map(|&q| quat::normalize(q)).collect();
        }
        let f = p.clamp(0., 1.) * n as f64;
        let k = (f as usize).min(n - 1);
        let u = f - k as f64;
        self.frames[k]
            .iter()
            .zip(&self.frames[k + 1])
            .map(|(a, b)| {
                let sign = if a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() < 0. {
                    -1.
                } else {
                    1.
                };
                quat::normalize([0, 1, 2, 3].map(|i| (1. - u) * a[i] + u * sign * b[i]))
            })
            .collect()
    }

    /// The material frame's normal d1 per output point, matching
    /// [`Playback::polylines`]; `None` when frames and rods don't match.
    pub fn frame_normals(&self, p: f64, x: &[DVec3], detail: usize) -> Option<Vec<Vec<DVec3>>> {
        let mut offs = vec![0];
        for r in &self.rods {
            offs.push(offs[offs.len() - 1] + r.len() - 1);
        }
        if self
            .frames
            .first()
            .is_none_or(|f| f.len() != offs[offs.len() - 1])
        {
            return None;
        }
        let d1: Vec<DVec3> = self
            .frames_at(p)
            .into_iter()
            .map(|q| quat::rotate(q, DVec3::X))
            .collect();
        let mut out = Vec::new();
        for (r, ids) in self.rods.iter().enumerate() {
            let seg = &d1[offs[r]..offs[r + 1]];
            let pts: Vec<DVec3> = ids.iter().map(|&i| x[i]).collect();
            let m = ids.len();
            let mut n = vec![DVec3::ZERO; m];
            n[0] = seg[0];
            n[m - 1] = seg[seg.len() - 1];
            for i in 1..m.saturating_sub(1) {
                n[i] = 0.5 * (seg[i - 1] + seg[i]);
            }
            let mut n = orthonormal(&n, &tangents(&pts));
            if detail > 1 && m >= 3 {
                let mut fine = Vec::new();
                for i in 0..m - 1 {
                    for k in 0..detail {
                        let u = k as f64 / detail as f64;
                        fine.push(n[i] * (1. - u) + n[i + 1] * u);
                    }
                }
                fine.push(n[m - 1]);
                let (fine_pts, _) = refine(&pts, &vec![0.; m], detail);
                n = orthonormal(&fine, &tangents(&fine_pts));
            }
            out.push(n);
        }
        Some(out)
    }
}

fn catmull(p0: DVec3, p1: DVec3, p2: DVec3, p3: DVec3, u: f64) -> DVec3 {
    0.5 * (2. * p1
        + (p2 - p0) * u
        + (2. * p0 - 5. * p1 + 4. * p2 - p3) * u * u
        + (3. * p1 - p0 - 3. * p2 + p3) * u * u * u)
}

/// In-between points by Catmull-Rom (the curve still passes through
/// every particle); radii linear.
pub fn refine(points: &[DVec3], radii: &[f64], detail: usize) -> (Vec<DVec3>, Vec<f64>) {
    let n = points.len();
    if detail <= 1 || n < 3 {
        return (points.to_vec(), radii.to_vec());
    }
    let mut ext = vec![2. * points[0] - points[1]];
    ext.extend_from_slice(points);
    ext.push(2. * points[n - 1] - points[n - 2]);
    let (mut out, mut rad) = (Vec::new(), Vec::new());
    for i in 0..n - 1 {
        for k in 0..detail {
            let u = k as f64 / detail as f64;
            out.push(catmull(ext[i], ext[i + 1], ext[i + 2], ext[i + 3], u));
            rad.push(radii[i] * (1. - u) + radii[i + 1] * u);
        }
    }
    out.push(points[n - 1]);
    rad.push(radii[n - 1]);
    (out, rad)
}

fn tangents(x: &[DVec3]) -> Vec<DVec3> {
    let n = x.len();
    if n < 2 {
        return vec![DVec3::ZERO; n];
    }
    (0..n)
        .map(|i| match i {
            0 => x[1] - x[0],
            _ if i == n - 1 => x[n - 1] - x[n - 2],
            _ => x[i + 1] - x[i - 1],
        })
        .collect()
}

fn orthonormal(n: &[DVec3], t: &[DVec3]) -> Vec<DVec3> {
    n.iter()
        .zip(t)
        .map(|(&n, &t)| {
            let tt = t.length_squared();
            let m = if tt > 1e-30 { n - n.dot(t) / tt * t } else { n };
            if m.length() < 1e-9 {
                n / n.length().max(1e-30)
            } else {
                m.normalize()
            }
        })
        .collect()
}

/// Growth plan: per rod its direction, arc offset from the root and
/// length, from one pose (the cable barely stretches).
pub struct GrowthPlan {
    pub forward: Vec<bool>,
    pub offset: Vec<f64>,
    pub length: Vec<f64>,
    pub total: f64,
}

fn polyline_length(p: &[DVec3]) -> f64 {
    p.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

pub fn growth_plan(rods: &[Vec<usize>], x0: &[DVec3]) -> GrowthPlan {
    let r_count = rods.len();
    let lengths: Vec<f64> = rods
        .iter()
        .map(|ids| polyline_length(&ids.iter().map(|&i| x0[i]).collect::<Vec<_>>()))
        .collect();
    let ends: Vec<(usize, usize)> = rods
        .iter()
        .map(|ids| (ids[0], ids[ids.len() - 1]))
        .collect();
    let mut degree = std::collections::BTreeMap::<usize, usize>::new();
    let mut incident = std::collections::BTreeMap::<usize, Vec<usize>>::new();
    for (r, &(a, b)) in ends.iter().enumerate() {
        *degree.entry(a).or_default() += 1;
        *degree.entry(b).or_default() += 1;
        incident.entry(a).or_default().push(r);
        incident.entry(b).or_default().push(r);
    }
    let mut forward = vec![true; r_count];
    let mut offset = vec![0.; r_count];
    let mut seen = vec![false; r_count];
    for r0 in 0..r_count {
        if seen[r0] {
            continue;
        }
        let (mut comp, mut stack) = (Vec::new(), vec![r0]);
        let mut comp_seen = std::collections::BTreeSet::from([r0]);
        while let Some(r) = stack.pop() {
            comp.push(r);
            for node in [ends[r].0, ends[r].1] {
                for &nb in &incident[&node] {
                    if comp_seen.insert(nb) {
                        stack.push(nb);
                    }
                }
            }
        }
        let nodes: std::collections::BTreeSet<usize> =
            comp.iter().flat_map(|&r| [ends[r].0, ends[r].1]).collect();
        let root = nodes
            .iter()
            .copied()
            .find(|n| degree[n] == 1)
            .unwrap_or(*nodes.first().unwrap_or(&0));
        let mut dist = std::collections::BTreeMap::from([(root, 0.)]);
        let mut queue = std::collections::VecDeque::from([root]);
        let mut placed = std::collections::BTreeSet::new();
        while let Some(node) = queue.pop_front() {
            for &r in &incident[&node] {
                if !placed.insert(r) {
                    continue;
                }
                seen[r] = true;
                let (a, b) = ends[r];
                forward[r] = node == a;
                offset[r] = dist[&node];
                let other = if node == a { b } else { a };
                let far = dist[&node] + lengths[r];
                if dist.get(&other).is_none_or(|&d| far < d) {
                    dist.insert(other, far);
                    queue.push_back(other);
                }
            }
        }
        for &r in &comp {
            if !seen[r] {
                seen[r] = true;
                offset[r] = 0.;
            }
        }
    }
    let total = (0..r_count)
        .map(|r| offset[r] + lengths[r])
        .fold(f64::NEG_INFINITY, f64::max);
    GrowthPlan {
        forward,
        offset,
        length: lengths,
        total: if r_count == 0 { 1. } else { total.max(1e-12) },
    }
}

/// The visible window (f0, f1) of each rod at growth g, in its stored
/// order; Min Tip keeps every visible rod at least that long.
pub fn growth_windows(pl: &GrowthPlan, g: f64, min_tip: f64) -> Vec<(f64, f64)> {
    let d = g.clamp(0., 1.) * pl.total;
    let floor = min_tip.max(0.);
    (0..pl.length.len())
        .map(|r| {
            let l = pl.length[r].max(1e-12);
            let mut v = (d - pl.offset[r]).clamp(0., l) / l;
            if floor > 0. {
                v = v.max(floor.min(l) / l);
            }
            if pl.forward[r] { (0., v) } else { (1. - v, 1.) }
        })
        .collect()
}

/// A polyline cut to the arc window; `rows` are per-point values cut
/// along (linear at the cuts). `None` when shorter than 2 µm.
pub fn growth_trim<T>(
    points: &[DVec3],
    window: (f64, f64),
    rows: &mut [&mut Vec<T>],
) -> Option<Vec<DVec3>>
where
    T: Copy
        + std::ops::Add<Output = T>
        + std::ops::Sub<Output = T>
        + std::ops::Mul<f64, Output = T>,
{
    let (f0, f1) = window;
    if points.len() < 2 || f1 - f0 <= 1e-9 {
        return None;
    }
    let seg: Vec<f64> = points.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let mut arc = vec![0.];
    for s in &seg {
        arc.push(arc[arc.len() - 1] + s);
    }
    let l = arc[arc.len() - 1];
    if l <= 0. || (f1 - f0) * l < 2e-6 {
        return None;
    }
    if f0 <= 1e-9 && f1 >= 1. - 1e-9 {
        return Some(points.to_vec());
    }
    let cut = |d: f64| {
        let i = (arc.partition_point(|&a| a <= d) as isize - 1).clamp(0, points.len() as isize - 2)
            as usize;
        let u = if seg[i] <= 0. {
            0.
        } else {
            (d - arc[i]) / seg[i]
        };
        (i, u.clamp(0., 1.))
    };
    let (ia, ua) = cut(f0 * l);
    let (ib, ub) = cut(f1 * l);
    fn build<
        T: Copy
            + std::ops::Add<Output = T>
            + std::ops::Sub<Output = T>
            + std::ops::Mul<f64, Output = T>,
    >(
        v: &[T],
        ia: usize,
        ua: f64,
        ib: usize,
        ub: f64,
    ) -> Vec<T> {
        let mut out = vec![v[ia] + (v[ia + 1] - v[ia]) * ua];
        out.extend_from_slice(&v[ia + 1..=ib]);
        out.push(v[ib] + (v[ib + 1] - v[ib]) * ub);
        out
    }
    let out = build(points, ia, ua, ib, ub);
    if polyline_length(&out) < 2e-6 {
        return None;
    }
    for r in rows.iter_mut() {
        if r.len() == points.len() {
            **r = build(r, ia, ua, ib, ub);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_wrap_hold_loop_and_ping_pong() {
        assert_eq!(wrap_time(-1., 0., 2., HOLD, HOLD), 0.);
        assert!((wrap_time(2.5, 0., 2., HOLD, LOOP) - 0.5).abs() < 1e-12);
        assert!((wrap_time(2.5, 0., 2., HOLD, PINGPONG) - 1.5).abs() < 1e-12);
        assert_eq!(wrap_time(1., 0., 2., LOOP, LOOP), 1.);
    }

    #[test]
    fn a_cache_round_trips() {
        let rods = vec![vec![0, 1, 2]];
        let poses = vec![vec![DVec3::ZERO, DVec3::X, DVec3::new(2., 0., 0.)]; 3];
        let frames = vec![vec![[1., 0., 0., 0.]; 2]; 3];
        let c = SimCache::pack(
            &rods,
            vec![0],
            1,
            vec![0., 0.5, 1.],
            &[0.003; 3],
            &poses,
            &frames,
            String::new(),
        );
        let json = serde_json::to_value(&c).unwrap();
        let back: SimCache = serde_json::from_value(json).unwrap();
        let p = back.unpack().unwrap();
        assert_eq!(p.rods, vec![vec![0, 1, 2]]);
        assert!((p.radius[1] - 0.003).abs() < 1e-9);
        assert!((p.progress_at(0.25) - 0.25).abs() < 1e-12);
        assert_eq!(p.interpolate(0.4)[2], DVec3::new(2., 0., 0.));
    }

    #[test]
    fn growth_trims_from_the_root() {
        let pl = growth_plan(
            &[vec![0, 1, 2]],
            &[DVec3::ZERO, DVec3::X, DVec3::new(2., 0., 0.)],
        );
        let w = growth_windows(&pl, 0.25, 0.);
        let mut rad = vec![1., 2., 3.];
        let pts = growth_trim(
            &[DVec3::ZERO, DVec3::X, DVec3::new(2., 0., 0.)],
            w[0],
            &mut [&mut rad],
        )
        .unwrap();
        assert_eq!(pts.len(), 2);
        assert!((pts[1].x - 0.5).abs() < 1e-12);
        assert!((rad[1] - 1.5).abs() < 1e-12);
    }
}
