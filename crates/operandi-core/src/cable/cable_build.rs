//! Cable meshes from paths (Cable Geometry's core).
//!
//! Ported from qkCableKit `libs/qkcable/geo/build.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! Roles come from the topology (`cable_topology`). A sheath with wires gets
//! a hollow mouth at that end (outer bevel, end ring, inner bevel, inner
//! wall down to the insert depth, hidden cap). Every wire starts hidden
//! inside the sheath on its packing slot, runs out of the mouth and fans
//! out onto its own curve over Fan Length. Free ends get bevelled caps.
//!
//! Orientation: frame (t, n, b) with b = t × n, ring point j at
//! φ_j = π + 2π (j + ½)/n. Every face points away from the material: out
//! on the outer wall, to the axis on the inner wall, out of the mouth on
//! the end face. Every count depends only on the input topology and the
//! settings (fixed topology), so an animated cable keeps its point order.
use crate::cable_frames::{
    Centerline, FrameSource, Sample, arc_length, path_frames, tangents, unit,
};
use crate::cable_profiles::Profile;
use crate::cable_sections::{OutputKind, radius_factor, refine, separate_duplicates};
use crate::cable_strands::{self, HIDE_RINGS, StripMode};
use crate::cable_topology::{self, End, PathIn, Plan, Role};
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A tube of its own path: a jacket, wire insulation or plain cable.
pub const ELEM_BODY: u8 = 0;
/// Bare conductor or strands at a stripped end.
pub const ELEM_CONDUCTOR: u8 = 1;
/// Rings of the inner wall down to the insert depth.
const K_INNER: usize = 4;
/// Points of a wire inside the sheath.
const K_INSERT: usize = 4;
/// Wires end before the inner cap.
const CORE_DEPTH: f64 = 0.85;
/// Strip at most this share of the free length.
const GROW_STRIP: f64 = 0.35;
/// A stripped end refines its last END_SEGMENTS segments END_FACTOR
/// times: a fixed number of extra rings, so the cut has room on coarse
/// curves and the topology never depends on the pose.
const END_SEGMENTS: usize = 4;
const END_FACTOR: usize = 4;
/// Insert depth at most this share of the sheath length.
const MAX_DEPTH: f64 = 0.4;
/// A wire's first segments are refined by a fixed factor before the fan
/// out (the exit bend needs rings; a fixed factor keeps counts stable).
const FAN_HEAD_SEGMENTS: usize = 3;
const FAN_HEAD_FACTOR: usize = 6;

/// Guideline for the tangent turn per ring, degrees.
fn turn_limit(kind: OutputKind) -> f64 {
    if kind == OutputKind::Faces { 15. } else { 30. }
}

/// Even side count 4 to 32 (caps made of quads need it).
pub fn even_sides(n: usize) -> usize {
    let n = n.clamp(4, 32);
    n + n % 2
}

/// The build settings (the op's values, checked).
#[derive(Clone)]
pub struct Settings {
    pub sides: usize,
    pub profile: Option<Arc<Profile>>,
    pub core_sides: usize,
    pub subdivide: usize,
    pub kind: OutputKind,
    pub edge: f64,
    pub up: DVec3,
    pub twist: f64,
    pub caps: bool,
    pub wall: f64,
    pub insert_depth: f64,
    pub fan_length: f64,
    pub open_ends: bool,
    pub slot_order: String,
    pub structure: bool,
    pub strip_ends: StripMode,
    pub strip_length: f64,
    pub conductor_ratio: f64,
    /// 0 Coarse, 1 Tubes, 2 Polylines (built as Tubes).
    pub strand_detail: u32,
    pub strand_count: usize,
    pub strand_lay: f64,
    pub strand_rings: usize,
    pub strand_jitter: f64,
    pub strand_splay: f64,
    pub seed: i64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            sides: 12,
            profile: None,
            core_sides: 8,
            subdivide: 1,
            kind: OutputKind::Faces,
            edge: 0.06,
            up: DVec3::Y,
            twist: 0.,
            caps: true,
            wall: 0.2,
            insert_depth: 3.,
            fan_length: 4.,
            open_ends: false,
            slot_order: String::new(),
            structure: true,
            strip_ends: StripMode::None,
            strip_length: 0.008,
            conductor_ratio: 0.55,
            strand_detail: 0,
            strand_count: 19,
            strand_lay: 12.,
            strand_rings: 8,
            strand_jitter: 0.15,
            strand_splay: 0.2,
            seed: 1,
        }
    }
}
impl Settings {
    /// Clamps every value into its range, as the kit did.
    pub fn checked(mut self) -> Self {
        self.sides = even_sides(self.sides);
        self.core_sides = even_sides(self.core_sides);
        self.subdivide = self.subdivide.max(1);
        self.edge = self.edge.clamp(0., 0.3);
        self.wall = self.wall.clamp(0.02, 0.9);
        self.insert_depth = self.insert_depth.max(0.1);
        self.fan_length = self.fan_length.max(0.01);
        self.strip_length = self.strip_length.max(0.);
        self.conductor_ratio = self.conductor_ratio.clamp(0.1, 0.95);
        self.strand_count = cable_strands::snap_count(self.strand_count);
        self.strand_lay = self.strand_lay.max(1.);
        self.strand_rings = self.strand_rings.clamp(3, 32);
        self.strand_jitter = self.strand_jitter.clamp(0., 1.);
        self.strand_splay = self.strand_splay.clamp(0., 2.);
        self
    }
}

/// One path to build.
#[derive(Clone, Debug, Default)]
pub struct CablePath {
    pub points: Vec<DVec3>,
    /// Per point, metres.
    pub radius: Vec<f64>,
    /// Cable Sim's material frame per point, if any.
    pub normals: Option<Vec<DVec3>>,
    /// Catmull-Rom pieces per segment; `None` takes the setting.
    pub subdivide: Option<usize>,
}

/// The built cables as one package.
#[derive(Debug, Default)]
pub struct Geometry {
    pub points: Vec<DVec3>,
    /// Quads (and profile cap triangles).
    pub polys: Vec<Vec<u32>>,
    /// The input path of each polygon (for tags).
    pub poly_path: Vec<usize>,
    /// `ELEM_*` per polygon.
    pub poly_elem: Vec<u8>,
    elem_now: u8,
    /// Wire path → (jacket path, its number in that jacket).
    pub cores: BTreeMap<usize, (usize, usize)>,
    pub rings: Vec<usize>,
    pub notes: Vec<String>,
    pub report: Vec<String>,
    worst_bend: Option<(f64, usize, DVec3)>,
    worst_turn: f64,
    moved: usize,
    /// The slot order Assign Slots would write.
    pub slot_suggestion: String,
    kind: OutputKind,
    frames_last: Option<(Vec<DVec3>, Vec<DVec3>)>,
    /// Path indices built with a profile.
    pub profiled: Vec<usize>,
}

impl Geometry {
    fn add_points(&mut self, pts: &[DVec3]) -> u32 {
        let base = self.points.len() as u32;
        self.points.extend_from_slice(pts);
        base
    }
}

/// A profile cap's triangles (ring indices).
type Tris = Arc<Vec<[usize; 3]>>;

/// How many sides a tube has: round with `n`, or a profile.
#[derive(Clone)]
enum Sides {
    Round(usize),
    Profile(Arc<Profile>),
}
impl Sides {
    fn count(&self) -> usize {
        match self {
            Sides::Round(n) => *n,
            Sides::Profile(p) => p.count,
        }
    }
}

/// Ring directions per point: unit offsets from the centre.
fn dirs(n_vec: &[DVec3], b_vec: &[DVec3], sides: &Sides, kind: OutputKind) -> Vec<Vec<DVec3>> {
    match sides {
        Sides::Profile(p) => {
            let q = p.ring(0., kind);
            n_vec
                .iter()
                .zip(b_vec)
                .map(|(&n, &b)| q.iter().map(|q| q[0] * b + q[1] * n).collect())
                .collect()
        }
        Sides::Round(sides) => {
            let phi: Vec<(f64, f64)> = (0..*sides)
                .map(|j| {
                    let a = std::f64::consts::PI
                        + std::f64::consts::TAU * (j as f64 + 0.5) / *sides as f64;
                    (a.cos(), a.sin())
                })
                .collect();
            n_vec
                .iter()
                .zip(b_vec)
                .map(|(&n, &b)| phi.iter().map(|&(c, s)| c * n + s * b).collect())
                .collect()
        }
    }
}

struct PathRings {
    rings: Vec<Vec<DVec3>>,
    dirs: Vec<Vec<DVec3>>,
    u: Vec<DVec3>,
    h: Vec<f64>,
}

/// Rings at the path points, with miter correction.
fn path_rings(
    geo: &mut Geometry,
    index: usize,
    x: &[DVec3],
    radius: &[f64],
    normals: &[DVec3],
    sides: &Sides,
    comp: f64,
) -> PathRings {
    let m = x.len();
    let h: Vec<f64> = x.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let u: Vec<DVec3> = x
        .windows(2)
        .zip(&h)
        .map(|(w, &h)| (w[1] - w[0]) / h.max(1e-300))
        .collect();
    let mut t_ring = vec![DVec3::ZERO; m];
    t_ring[0] = u[0];
    t_ring[m - 1] = u[m - 2];
    let mut theta = vec![0.; m];
    let mut kdir = vec![DVec3::ZERO; m];
    for i in 1..m.saturating_sub(1) {
        let bis = u[i - 1] + u[i];
        let ln = bis.length();
        t_ring[i] = if ln > 1e-9 { bis / ln } else { u[i] };
        theta[i] = u[i - 1].dot(u[i]).clamp(-1., 1.).acos();
        let k = u[i] - u[i - 1];
        let k = k - k.dot(t_ring[i]) * t_ring[i];
        let kl = k.length();
        kdir[i] = if kl > 1e-12 { k / kl } else { DVec3::ZERO };
    }
    let n_vec: Vec<DVec3> = normals
        .iter()
        .zip(&t_ring)
        .map(|(&n, &t)| unit(n - n.dot(t) * t))
        .collect();
    let b_vec: Vec<DVec3> = t_ring
        .iter()
        .zip(&n_vec)
        .map(|(t, n)| t.cross(*n))
        .collect();
    let d = dirs(&n_vec, &b_vec, sides, geo.kind);
    geo.frames_last = Some((n_vec, b_vec));
    // Miter: a round ring in the miter plane is cos(θ/2) too narrow across
    // the segment; stretch by 1/cos(θ/2) in the direction of curvature.
    let rings: Vec<Vec<DVec3>> = (0..m)
        .map(|i| {
            let stretch = 1. / (0.5 * theta[i]).cos().max(0.25);
            d[i].iter()
                .map(|&dir| {
                    let off = dir * radius[i] * comp;
                    let along = off.dot(kdir[i]);
                    x[i] + off + (stretch - 1.) * along * kdir[i]
                })
                .collect()
        })
        .collect();
    if m > 2 {
        let reach = match sides {
            Sides::Profile(p) => p.reach,
            Sides::Round(_) => 1.,
        };
        let mut best = (f64::MIN, 0);
        for i in 1..m - 1 {
            let hmin = h[i - 1].min(h[i]);
            let ratio = reach * radius[i] * (0.5 * theta[i]).tan() / (0.5 * hmin).max(1e-300);
            if ratio > best.0 {
                best = (ratio, i);
            }
        }
        if best.0 > 1. && geo.worst_bend.is_none_or(|w| best.0 > w.0) {
            geo.worst_bend = Some((best.0, index, x[best.1]));
        }
        let max_turn = theta.iter().copied().fold(0., f64::max).to_degrees();
        geo.worst_turn = geo.worst_turn.max(max_turn);
    }
    PathRings {
        rings,
        dirs: d,
        u,
        h,
    }
}

fn ring_at(center: DVec3, dirs: &[DVec3], r: f64) -> Vec<DVec3> {
    dirs.iter().map(|&d| center + d * r).collect()
}

fn round_dirs(sample: &Sample, sides: usize) -> Vec<DVec3> {
    let b = sample.tan.cross(sample.nrm);
    dirs(&[sample.nrm], &[b], &Sides::Round(sides), OutputKind::Faces).remove(0)
}

/// Rings at one end, from the tube towards the end and, for a mouth,
/// further inward. The first replaces the path ring at that end. Returns
/// the rings and the cap's centre (`None`: open).
#[allow(clippy::too_many_arguments)]
fn end_rings(
    end: usize,
    cl: &Centerline,
    pr: &PathRings,
    s: &Settings,
    depth: f64,
    geo: &mut Geometry,
    index: usize,
    mouth: bool,
    wall: Option<f64>,
) -> (Vec<Vec<DVec3>>, Option<DVec3>) {
    let m = cl.x.len();
    let i = if end == 1 { m - 1 } else { 0 };
    let o = if end == 1 {
        pr.u[pr.u.len() - 1]
    } else {
        -pr.u[0]
    };
    let (xe, d) = (cl.x[i], &pr.dirs[i]);
    let comp = radius_factor(s.kind, d.len());
    let r = cl.radius[i];
    let w = s.edge * r;
    let subd = s.kind != OutputKind::Faces;
    let mut seq = Vec::new();
    if !s.caps && !mouth {
        return (vec![pr.rings[i].clone()], None);
    }
    if !mouth {
        if w > 0. {
            if subd {
                seq.push(ring_at(xe - 2. * w * o, d, r * comp));
            }
            seq.push(ring_at(xe - w * o, d, r * comp));
            seq.push(ring_at(xe, d, (r - w) * comp));
            if subd {
                seq.push(ring_at(xe, d, (r - 2. * w) * comp));
            }
            let h_end = if end == 1 {
                pr.h[pr.h.len() - 1]
            } else {
                pr.h[0]
            };
            if h_end < (if subd { 3. } else { 1.5 }) * w {
                geo.notes.push(format!(
                    "Path {index}: the end segment is shorter than the bevel (reduce Edge Width)"
                ));
            }
        } else {
            seq.push(pr.rings[i].clone());
        }
        return (seq, Some(xe));
    }
    let r_in = r * (1. - wall.unwrap_or(s.wall));
    let wm = w.min((r - r_in) / if subd { 5. } else { 3. });
    if wm > 0. {
        if subd {
            seq.push(ring_at(xe - 2. * wm * o, d, r * comp));
        }
        seq.push(ring_at(xe - wm * o, d, r * comp));
        seq.push(ring_at(xe, d, (r - wm) * comp));
        if subd {
            seq.push(ring_at(xe, d, (r - 2. * wm) * comp));
            seq.push(ring_at(xe, d, (r_in + 2. * wm) * comp));
        }
        seq.push(ring_at(xe, d, (r_in + wm) * comp));
        seq.push(ring_at(xe - wm * o, d, r_in * comp));
        if subd {
            seq.push(ring_at(xe - 2. * wm * o, d, r_in * comp));
        }
    } else {
        seq.push(pr.rings[i].clone());
        seq.push(ring_at(xe, d, r_in * comp));
    }
    let s_end = if end == 1 { cl.length } else { 0. };
    let sign = if end == 1 { -1. } else { 1. };
    for k in 1..=K_INNER {
        let q = cl.at(s_end + sign * depth * k as f64 / K_INNER as f64);
        let dd = round_dirs(&q, d.len());
        seq.push(ring_at(q.pos, &dd, q.rad * (1. - s.wall) * comp));
    }
    let center = cl.at(s_end + sign * depth).pos;
    (seq, Some(center))
}

/// Points and polygons of a tube: its ring sequence plus a cap at each
/// end (fans of quads around a centre point, one quad for 4 sides, or the
/// profile's triangles).
fn emit(
    geo: &mut Geometry,
    index: usize,
    all_rings: &[Vec<DVec3>],
    c0: Option<DVec3>,
    c1: Option<DVec3>,
    prof_caps: Option<(Option<Tris>, Option<Tris>)>,
) {
    let r_count = all_rings.len();
    let sides = all_rings[0].len();
    let fan0 = c0.is_some() && sides > 4;
    let fan1 = c1.is_some() && sides > 4;
    let mut stack = Vec::with_capacity(r_count * sides + 2);
    if fan0 {
        stack.push(c0.unwrap_or_default());
    }
    for ring in all_rings {
        stack.extend_from_slice(ring);
    }
    if fan1 {
        stack.push(c1.unwrap_or_default());
    }
    let base = geo.add_points(&stack);
    let cs = base;
    let r0 = base + u32::from(fan0);
    let ce = r0 + (r_count * sides) as u32;
    let idx = |ring: usize, j: usize| r0 + (ring * sides + j % sides) as u32;
    let push = |geo: &mut Geometry, p: Vec<u32>| {
        geo.polys.push(p);
        geo.poly_path.push(index);
    };
    if c0.is_some() && sides == 4 {
        push(geo, vec![idx(0, 3), idx(0, 2), idx(0, 1), idx(0, 0)]);
    } else if fan0 {
        for k in 0..sides / 2 {
            push(
                geo,
                vec![cs, idx(0, 2 * k + 2), idx(0, 2 * k + 1), idx(0, 2 * k)],
            );
        }
    }
    if let Some((Some(start), _)) = &prof_caps {
        for &[a, b, c] in start.iter() {
            push(geo, vec![idx(0, c), idx(0, b), idx(0, a)]);
        }
    }
    for ring in 0..r_count - 1 {
        for j in 0..sides {
            push(
                geo,
                vec![
                    idx(ring, j),
                    idx(ring, j + 1),
                    idx(ring + 1, j + 1),
                    idx(ring + 1, j),
                ],
            );
        }
    }
    let last = r_count - 1;
    if c1.is_some() && sides == 4 {
        push(
            geo,
            vec![idx(last, 0), idx(last, 1), idx(last, 2), idx(last, 3)],
        );
    } else if fan1 {
        for k in 0..sides / 2 {
            push(
                geo,
                vec![
                    ce,
                    idx(last, 2 * k),
                    idx(last, 2 * k + 1),
                    idx(last, 2 * k + 2),
                ],
            );
        }
    }
    if let Some((_, Some(stop))) = &prof_caps {
        for &[a, b, c] in stop.iter() {
            push(geo, vec![idx(last, a), idx(last, b), idx(last, c)]);
        }
    }
    let elem = geo.elem_now;
    let missing = geo.polys.len() - geo.poly_elem.len();
    geo.poly_elem.extend(std::iter::repeat_n(elem, missing));
    geo.rings.push(r_count);
}

/// One tube along `cl` with a cap or mouth per end; `walls` replaces the
/// wall share per end (an insulation cut).
#[allow(clippy::too_many_arguments)]
fn tube(
    geo: &mut Geometry,
    index: usize,
    cl: &Centerline,
    s: &Settings,
    sides: &Sides,
    ends: [End; 2],
    depth: [f64; 2],
    walls: [Option<f64>; 2],
) {
    if cl.x.len() < 2 {
        return;
    }
    if let Sides::Profile(prof) = sides {
        tube_profile(geo, index, cl, s, prof, ends, depth, walls);
        return;
    }
    let comp = radius_factor(s.kind, sides.count());
    let pr = path_rings(geo, index, &cl.x, &cl.radius, &cl.n, sides, comp);
    let (start, c0) = end_rings(
        0,
        cl,
        &pr,
        s,
        depth[0],
        geo,
        index,
        ends[0] == End::Mouth,
        walls[0],
    );
    let (stop, c1) = end_rings(
        1,
        cl,
        &pr,
        s,
        depth[1],
        geo,
        index,
        ends[1] == End::Mouth,
        walls[1],
    );
    let m = cl.x.len();
    let mut all: Vec<Vec<DVec3>> = start.into_iter().rev().collect();
    all.extend(pr.rings[1..m - 1].iter().cloned());
    all.extend(stop);
    emit(geo, index, &all, c0, c1, None);
}

#[allow(clippy::too_many_arguments)]
fn tube_profile(
    geo: &mut Geometry,
    index: usize,
    cl: &Centerline,
    s: &Settings,
    prof: &Arc<Profile>,
    ends: [End; 2],
    depth: [f64; 2],
    walls: [Option<f64>; 2],
) {
    let sides = Sides::Profile(prof.clone());
    let pr = path_rings(geo, index, &cl.x, &cl.radius, &cl.n, &sides, 1.);
    let frame = geo.frames_last.clone().unwrap_or_default();
    let (start, c0, d0) = end_rings_profile(
        0,
        cl,
        &pr,
        s,
        depth[0],
        geo,
        index,
        ends[0] == End::Mouth,
        walls[0],
        prof,
        &frame,
    );
    let (stop, c1, d1) = end_rings_profile(
        1,
        cl,
        &pr,
        s,
        depth[1],
        geo,
        index,
        ends[1] == End::Mouth,
        walls[1],
        prof,
        &frame,
    );
    let m = cl.x.len();
    let mut all: Vec<Vec<DVec3>> = start.into_iter().rev().collect();
    all.extend(pr.rings[1..m - 1].iter().cloned());
    all.extend(stop);
    let caps = (
        c0.and(d0).map(|d| prof.cap(d)),
        c1.and(d1).map(|d| prof.cap(d)),
    );
    emit(geo, index, &all, None, None, Some(caps));
}

/// [`end_rings`] for a profile: every radius r of the round version
/// becomes the inset (R − r)/R of the contour. Returns the rings, the
/// cap's centre and the inset of the ring the cap closes.
#[allow(clippy::too_many_arguments)]
fn end_rings_profile(
    end: usize,
    cl: &Centerline,
    pr: &PathRings,
    s: &Settings,
    depth: f64,
    geo: &mut Geometry,
    index: usize,
    mouth: bool,
    wall: Option<f64>,
    prof: &Profile,
    frame: &(Vec<DVec3>, Vec<DVec3>),
) -> (Vec<Vec<DVec3>>, Option<DVec3>, Option<f64>) {
    let m = cl.x.len();
    let i = if end == 1 { m - 1 } else { 0 };
    let o = if end == 1 {
        pr.u[pr.u.len() - 1]
    } else {
        -pr.u[0]
    };
    let xe = cl.x[i];
    let (n_i, b_i) = (frame.0[i], frame.1[i]);
    let r = cl.radius[i];
    let kind = s.kind;
    let ring = |center: DVec3, inset: f64, nv: DVec3, bv: DVec3, rad: f64| -> Vec<DVec3> {
        prof.ring(inset, kind)
            .iter()
            .map(|q| center + rad * (q[0] * bv + q[1] * nv))
            .collect()
    };
    let w = s.edge * r;
    let we = s.edge;
    let subd = kind != OutputKind::Faces;
    let mut seq = Vec::new();
    if !s.caps && !mouth {
        return (vec![pr.rings[i].clone()], None, None);
    }
    if !mouth {
        let mut cap = 0.;
        if w > 0. {
            if subd {
                seq.push(ring(xe - 2. * w * o, 0., n_i, b_i, r));
            }
            seq.push(ring(xe - w * o, 0., n_i, b_i, r));
            seq.push(ring(xe, we, n_i, b_i, r));
            cap = we;
            if subd {
                seq.push(ring(xe, 2. * we, n_i, b_i, r));
                cap = 2. * we;
            }
            let h_end = if end == 1 {
                pr.h[pr.h.len() - 1]
            } else {
                pr.h[0]
            };
            if h_end < (if subd { 3. } else { 1.5 }) * w {
                geo.notes.push(format!(
                    "Path {index}: the end segment is shorter than the bevel (reduce Edge Width)"
                ));
            }
        } else {
            seq.push(pr.rings[i].clone());
        }
        return (seq, Some(xe), Some(cap));
    }
    let wl = wall.unwrap_or(s.wall);
    let wm = w.min(r * wl / if subd { 5. } else { 3. });
    let wn = wm / r;
    if wm > 0. {
        if subd {
            seq.push(ring(xe - 2. * wm * o, 0., n_i, b_i, r));
        }
        seq.push(ring(xe - wm * o, 0., n_i, b_i, r));
        seq.push(ring(xe, wn, n_i, b_i, r));
        if subd {
            seq.push(ring(xe, 2. * wn, n_i, b_i, r));
            seq.push(ring(xe, wl - 2. * wn, n_i, b_i, r));
        }
        seq.push(ring(xe, wl - wn, n_i, b_i, r));
        seq.push(ring(xe - wm * o, wl, n_i, b_i, r));
        if subd {
            seq.push(ring(xe - 2. * wm * o, wl, n_i, b_i, r));
        }
    } else {
        seq.push(pr.rings[i].clone());
        seq.push(ring(xe, wl, n_i, b_i, r));
    }
    let s_end = if end == 1 { cl.length } else { 0. };
    let sign = if end == 1 { -1. } else { 1. };
    for k in 1..=K_INNER {
        let q = cl.at(s_end + sign * depth * k as f64 / K_INNER as f64);
        seq.push(ring(q.pos, s.wall, q.nrm, q.tan.cross(q.nrm), q.rad));
    }
    let center = cl.at(s_end + sign * depth).pos;
    (seq, Some(center), Some(s.wall))
}

/// Duplicates moved apart, refined (Catmull-Rom), radius and normals
/// carried along.
fn prepare(path: &CablePath, s: &Settings, geo: &mut Geometry) -> PathIn {
    let mut pts = path.points.clone();
    let rad = path.radius.clone();
    geo.moved += separate_duplicates(&mut pts, &rad);
    let sub = path.subdivide.unwrap_or(s.subdivide).max(1);
    let mut fine = refine(&pts, &rad, path.normals.as_deref(), sub);
    geo.moved += separate_duplicates(&mut fine.points, &fine.radius);
    PathIn {
        points: fine.points,
        radius: fine.radius,
        normals: fine.normals,
    }
}

fn smoothstep_fall(u: f64) -> f64 {
    let u = u.clamp(0., 1.);
    1. - u * u * (3. - 2. * u)
}

/// The first `FAN_HEAD_SEGMENTS` segments split into `FAN_HEAD_FACTOR`
/// parts each (linear), radius and normals along.
fn refine_head(
    x: &[DVec3],
    rad: &[f64],
    nrm: Option<&[DVec3]>,
) -> (Vec<DVec3>, Vec<f64>, Option<Vec<DVec3>>) {
    let m = FAN_HEAD_SEGMENTS.min(x.len().saturating_sub(1));
    if m < 1 {
        return (x.to_vec(), rad.to_vec(), nrm.map(<[DVec3]>::to_vec));
    }
    let mut nx = Vec::new();
    let mut nr = Vec::new();
    let mut nn = nrm.map(|_| Vec::new());
    for i in 0..m {
        for k in 0..FAN_HEAD_FACTOR {
            let f = k as f64 / FAN_HEAD_FACTOR as f64;
            nx.push(x[i] + f * (x[i + 1] - x[i]));
            nr.push(rad[i] + f * (rad[i + 1] - rad[i]));
            if let (Some(nn), Some(n)) = (&mut nn, nrm) {
                nn.push(unit(n[i] + f * (n[i + 1] - n[i])));
            }
        }
    }
    nx.extend_from_slice(&x[m..]);
    nr.extend_from_slice(&rad[m..]);
    if let (Some(nn), Some(n)) = (&mut nn, nrm) {
        nn.extend_from_slice(&n[m..]);
    }
    (nx, nr, nn)
}

/// A wire's centre line: a hidden piece inside the sheath on its slot, then
/// its own curve plus the slot offset × w(s), with w falling from 1 to 0
/// over `fan` (smoothstep). The wire starts at the junction. Returns
/// (points, radius, normals, start normal).
#[allow(clippy::too_many_arguments)]
fn insert_core(
    points: &[DVec3],
    radius: &[f64],
    normals: Option<&[DVec3]>,
    jacket: &Centerline,
    mouth_end: usize,
    rho: f64,
    theta: f64,
    depth: f64,
    fan: f64,
) -> (Vec<DVec3>, Vec<f64>, Option<Vec<DVec3>>, DVec3) {
    let s_m = if mouth_end == 1 { jacket.length } else { 0. };
    let sign = if mouth_end == 1 { -1. } else { 1. };
    let inside: Vec<Sample> = (0..K_INSERT)
        .map(|k| jacket.at(s_m + sign * depth * (K_INSERT - k) as f64 / K_INSERT as f64))
        .collect();
    let x_in: Vec<DVec3> = inside
        .iter()
        .map(|q| {
            let t_out = if mouth_end == 1 { q.tan } else { -q.tan };
            let b = t_out.cross(q.nrm);
            q.pos + rho * (theta.cos() * q.nrm + theta.sin() * b)
        })
        .collect();
    let (x, rad, nrm_c) = refine_head(points, radius, normals);
    let tc = tangents(&x);
    let mouth = jacket.at(s_m);
    let n_m = mouth.nrm;
    let rc = crate::cable_frames::double_reflection(&x, &tc, n_m - n_m.dot(tc[0]) * tc[0]);
    let s_arc = arc_length(&x);
    let t_m = if mouth_end == 1 {
        mouth.tan
    } else {
        -mouth.tan
    };
    let b_m = t_m.cross(n_m);
    let slot_m = mouth.pos + rho * (theta.cos() * n_m + theta.sin() * b_m);
    let x_own: Vec<DVec3> = (0..x.len())
        .map(|i| {
            let wgt = smoothstep_fall(s_arc[i] / fan.max(1e-9));
            let bc = tc[i].cross(rc[i]);
            let off = x[i] + wgt * rho * (theta.cos() * rc[i] + theta.sin() * bc);
            // The direction blends too: from a straight line out of the slot
            // along the sheath to the wire's own curve, so the wire leaves
            // the mouth parallel to the sheath.
            let line = slot_m + s_arc[i] * t_m;
            wgt * line + (1. - wgt) * off
        })
        .collect();
    let mut full_x = x_in;
    full_x.extend(x_own);
    let mut full_r = vec![rad[1.min(rad.len() - 1)]; K_INSERT];
    full_r.extend(rad);
    let given = nrm_c.map(|n| {
        let mut g: Vec<DVec3> = inside.iter().map(|q| q.nrm).collect();
        g.extend(n);
        g
    });
    (full_x, full_r, given, inside[0].nrm)
}

/// The centre line with the last END_SEGMENTS segments at each end in
/// `ends` split END_FACTOR times (by arc length; old points kept).
fn refine_ends(cl: &Centerline, ends: &[usize]) -> Centerline {
    let m = cl.x.len();
    let k = END_SEGMENTS.min(m - 1);
    let mut split = BTreeSet::new();
    for &e in ends {
        if e == 1 {
            split.extend(m - 1 - k..m - 1);
        } else {
            split.extend(0..k);
        }
    }
    let mut s_new = cl.s.clone();
    let mut added = false;
    for &i in &split {
        if cl.s[i + 1] - cl.s[i] > 1e-12 {
            for j in 1..END_FACTOR {
                s_new.push(cl.s[i] + (cl.s[i + 1] - cl.s[i]) * j as f64 / END_FACTOR as f64);
            }
            added = true;
        }
    }
    if !added {
        return cl.clone();
    }
    s_new.sort_by(f64::total_cmp);
    Centerline::from_samples(&cl.at_many(&s_new))
}

/// Conductor or strands at the stripped end `end`, starting HIDE_RINGS
/// ring spans before the insulation cut.
#[allow(clippy::too_many_arguments)]
fn emit_strip(
    geo: &mut Geometry,
    index: usize,
    cl: &Centerline,
    s: &Settings,
    end: usize,
    h_end: f64,
    strip: f64,
    prof: Option<&Arc<Profile>>,
) {
    let r_end = if end == 1 {
        cl.radius[cl.radius.len() - 1]
    } else {
        cl.radius[0]
    };
    let r_cond = s.conductor_ratio * r_end;
    let hide = HIDE_RINGS * h_end;
    let (s0, s1) = if end == 1 {
        (cl.length - strip - hide, cl.length)
    } else {
        (strip + hide, 0.)
    };
    let count = s.strand_rings.max(4);
    let mut piece = cable_strands::resample(cl, s0, s1, count);
    if end == 0 {
        for q in &mut piece {
            q.tan = -q.tan; // the tangent in running direction
        }
    }
    geo.elem_now = ELEM_CONDUCTOR;
    match prof {
        None => emit_conductor(geo, index, s, &piece, r_cond),
        Some(p) => {
            // One conductor per profile position (Twin: two, Ribbon: a row).
            for (x, y, r_max) in p.conductors() {
                let shifted: Vec<Sample> = piece
                    .iter()
                    .map(|q| {
                        // The ring frame's binormal, as the tube used it.
                        let bvec = if end == 0 {
                            (-q.tan).cross(q.nrm)
                        } else {
                            q.tan.cross(q.nrm)
                        };
                        Sample {
                            pos: q.pos + r_end * (x * bvec + y * q.nrm),
                            ..*q
                        }
                    })
                    .collect();
                emit_conductor(
                    geo,
                    index,
                    s,
                    &shifted,
                    r_end * s.conductor_ratio.min(r_max),
                );
            }
        }
    }
    geo.elem_now = ELEM_BODY;
}

fn emit_conductor(geo: &mut Geometry, index: usize, s: &Settings, piece: &[Sample], r_cond: f64) {
    if s.strand_detail == 0 {
        let cl = Centerline::new(
            piece.iter().map(|q| q.pos).collect(),
            vec![r_cond; piece.len()],
            piece.iter().map(|q| q.tan).collect(),
            piece.iter().map(|q| q.nrm).collect(),
        );
        tube(
            geo,
            index,
            &cl,
            s,
            &Sides::Round(s.core_sides),
            [End::Cap; 2],
            [0.; 2],
            [None; 2],
        );
        return;
    }
    if s.strand_detail == 2 {
        geo.notes
            .push("Strand Detail Polylines is not available yet, Tubes is used".into());
    }
    for strand in cable_strands::strand_paths(
        piece,
        r_cond,
        s.strand_count,
        s.strand_lay,
        s.strand_jitter,
        s.strand_splay,
        s.seed,
        index,
    ) {
        let t = tangents(&strand.points);
        let n: Vec<DVec3> = strand
            .e_r
            .iter()
            .zip(&t)
            .map(|(&e, &t)| unit(e - e.dot(t) * t))
            .collect();
        let cl = Centerline::new(strand.points, vec![strand.radius; t.len()], t, n);
        tube(
            geo,
            index,
            &cl,
            s,
            &Sides::Round(4),
            [End::Cap; 2],
            [0.; 2],
            [None; 2],
        );
    }
}

/// The wires' packing slots at the mouths of sheath `pi`, plus the slot
/// order suggestion: sorted by exit angle, the start turned so the slots
/// lie closest to the wires' directions.
fn assign_slots(geo: &mut Geometry, plans: &mut [Plan], pi: usize, cl: &Centerline, s: &Settings) {
    plans[pi].slot_geo = [BTreeMap::new(), BTreeMap::new()];
    for end in 0..2 {
        let cores = plans[pi].cores[end].clone();
        if plans[pi].ends[end] != End::Mouth || cores.is_empty() {
            continue;
        }
        let r = if end == 1 {
            cl.radius[cl.radius.len() - 1]
        } else {
            cl.radius[0]
        };
        let r_in = r * (1. - s.wall);
        let radii: Vec<f64> = cores
            .iter()
            .map(|&ci| cable_topology::median_radius(&plans[ci].radius))
            .collect();
        let (rho, theta, fits) = cable_topology::slots(&radii, r_in, plans[pi].slot_start[end]);
        if !fits {
            let list: Vec<String> = radii.iter().map(|r| format!("{:.2}", 1e3 * r)).collect();
            geo.notes.push(format!(
                "The wires of path {} do not fit into the sheath (inner radius {:.2} mm, wires {} \
                 mm): building anyway",
                plans[pi].index(),
                1e3 * r_in,
                list.join("/")
            ));
        }
        for (k, &ci) in cores.iter().enumerate() {
            plans[pi].slot_geo[end].insert(ci, (rho[k], theta[k]));
        }
        let mouth = cl.at(if end == 1 { cl.length } else { 0. });
        let t_out = if end == 1 { mouth.tan } else { -mouth.tan };
        let b = t_out.cross(mouth.nrm);
        let fan = s.fan_length * r;
        let mut alpha: BTreeMap<usize, f64> = BTreeMap::new();
        let mut radius_of: BTreeMap<usize, f64> = BTreeMap::new();
        for &ci in &cores {
            let c = &plans[ci];
            let mut q = c.points.clone();
            if (q[q.len() - 1] - mouth.pos).length() < (q[0] - mouth.pos).length() {
                q.reverse();
            }
            let sc = arc_length(&q);
            let j = sc.partition_point(|&v| v < fan).min(q.len() - 1);
            let v = q[j] - mouth.pos;
            alpha.insert(c.index(), v.dot(b).atan2(v.dot(mouth.nrm)));
            radius_of.insert(c.index(), cable_topology::median_radius(&c.radius));
        }
        let mut ranked: Vec<usize> = alpha.keys().copied().collect();
        ranked.sort_by(|a, b| alpha[a].total_cmp(&alpha[b]));
        let rr: Vec<f64> = ranked.iter().map(|i| radius_of[i]).collect();
        let (_rho, base, _fits) = cable_topology::slots(&rr, r_in, 0.);
        let (mut ss, mut cc) = (0., 0.);
        for (k, i) in ranked.iter().enumerate() {
            let d = alpha[i] - base[k];
            ss += d.sin();
            cc += d.cos();
        }
        let start = ss.atan2(cc).to_degrees();
        let ids: Vec<String> = ranked.iter().map(ToString::to_string).collect();
        let part = format!("{}@{:.0}", ids.join(","), start);
        if geo.slot_suggestion.is_empty() {
            geo.slot_suggestion = part;
        } else {
            geo.slot_suggestion = format!("{}; {part}", geo.slot_suggestion);
        }
    }
}

/// Every path into one package.
pub fn build(paths: &[CablePath], s: &Settings) -> Geometry {
    let mut geo = Geometry {
        kind: s.kind,
        ..Default::default()
    };
    let mut valid = Vec::new();
    let mut prepared = Vec::new();
    for (k, path) in paths.iter().enumerate() {
        if path.points.len() < 2 {
            geo.notes
                .push(format!("Path {k} has fewer than two points and is skipped"));
            continue;
        }
        valid.push(k);
        prepared.push(prepare(path, s, &mut geo));
    }
    let (mut plans, report, notes) =
        cable_topology::plan(&prepared, &s.slot_order, s.open_ends, s.structure);
    for p in &mut plans {
        for src in &mut p.sources {
            *src = valid[*src];
        }
    }
    geo.report.extend(report);
    geo.notes.extend(notes);

    let mut depth: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    let mut lines: BTreeMap<usize, Centerline> = BTreeMap::new();
    let mut fallback = Vec::new();
    let mut done = BTreeSet::new();
    let mut guard = 0;
    while done.len() < plans.len() && guard < 4 * plans.len() + 4 {
        guard += 1;
        for pi in 0..plans.len() {
            if done.contains(&pi) {
                continue;
            }
            if plans[pi]
                .insert
                .iter()
                .flatten()
                .any(|ins| !done.contains(&ins.0))
            {
                continue; // the sheath first
            }
            let mut x = plans[pi].points.clone();
            let mut r = plans[pi].radius.clone();
            let mut given = plans[pi].normals.clone();
            let mut r0 = None;
            for end in 0..2 {
                let Some((jp, jend)) = plans[pi].insert[end] else {
                    continue;
                };
                let jcl = &lines[&jp];
                let (rho, theta) = plans[jp].slot_geo[jend]
                    .get(&pi)
                    .copied()
                    .unwrap_or((0., 0.));
                let cdepth = CORE_DEPTH * depth.get(&(jp, jend)).copied().unwrap_or(0.);
                let jr = if jend == 1 {
                    jcl.radius[jcl.radius.len() - 1]
                } else {
                    jcl.radius[0]
                };
                let fan = s.fan_length * jr;
                if end == 0 {
                    let (nx, nr, ng, start) =
                        insert_core(&x, &r, given.as_deref(), jcl, jend, rho, theta, cdepth, fan);
                    (x, r, given, r0) = (nx, nr, ng, Some(start));
                } else {
                    let rx: Vec<DVec3> = x.iter().rev().copied().collect();
                    let rr: Vec<f64> = r.iter().rev().copied().collect();
                    let rg: Option<Vec<DVec3>> =
                        given.as_ref().map(|g| g.iter().rev().copied().collect());
                    let (nx, nr, ng, _) =
                        insert_core(&rx, &rr, rg.as_deref(), jcl, jend, rho, theta, cdepth, fan);
                    x = nx.into_iter().rev().collect();
                    r = nr.into_iter().rev().collect();
                    given = ng.map(|g| g.into_iter().rev().collect());
                }
            }
            let (t, n, source, fell_back) = path_frames(&x, s.up, given.as_deref(), s.twist, r0);
            if fell_back && source == FrameSource::Up {
                fallback.push(plans[pi].index());
            }
            let cl = Centerline::new(x, r, t, n);
            for end in 0..2 {
                if plans[pi].ends[end] == End::Mouth {
                    let rr = if end == 1 {
                        cl.radius[cl.radius.len() - 1]
                    } else {
                        cl.radius[0]
                    };
                    let mut d = s.insert_depth * rr;
                    if d > MAX_DEPTH * cl.length {
                        geo.notes.push(format!(
                            "Path {}: insert depth reduced to {:.1} mm (sheath too short)",
                            plans[pi].index(),
                            1e3 * MAX_DEPTH * cl.length
                        ));
                        d = MAX_DEPTH * cl.length;
                    }
                    depth.insert((pi, end), d);
                }
            }
            assign_slots(&mut geo, &mut plans, pi, &cl, s);
            lines.insert(pi, cl);
            done.insert(pi);
        }
    }
    for (pi, p) in plans.iter_mut().enumerate() {
        if let std::collections::btree_map::Entry::Vacant(slot) = lines.entry(pi) {
            geo.notes.push(format!(
                "Path {}: wire without a usable sheath, built as a single tube",
                p.index()
            ));
            let (t, n, _, _) = path_frames(&p.points, s.up, p.normals.as_deref(), s.twist, None);
            slot.insert(Centerline::new(p.points.clone(), p.radius.clone(), t, n));
            p.ends = [End::Cap; 2];
        }
    }

    // Wires numbered per jacket.
    let mut by_jacket: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for p in &plans {
        if p.role != Role::Core {
            continue;
        }
        if let Some((jp, _)) = p.insert.iter().flatten().next() {
            by_jacket
                .entry(plans[*jp].index())
                .or_default()
                .push(p.index());
        }
    }
    for (j, mut ws) in by_jacket {
        ws.sort();
        for (k, w) in ws.into_iter().enumerate() {
            geo.cores.insert(w, (j, k + 1));
        }
    }

    for (pi, p) in plans.iter().enumerate() {
        let mut sides = if matches!(p.role, Role::Jacket | Role::Plain) {
            Sides::Round(s.sides)
        } else {
            Sides::Round(s.core_sides)
        };
        if p.role == Role::Plain
            && let Some(prof) = &s.profile
        {
            sides = Sides::Profile(prof.clone());
            geo.profiled.push(p.index());
        }
        let mut ends = p.ends.map(|e| {
            if e == End::Mouth {
                End::Mouth
            } else {
                End::Cap
            }
        });
        let mut walls = [None, None];
        let mut cl = lines[&pi].clone();
        let mut stripped = Vec::new();
        let mut strip_of = [0.; 2];
        let mut h_at = [0.; 2];
        if s.strip_ends != StripMode::None && s.strip_length > 0. && p.role != Role::Jacket {
            stripped = cable_strands::strip_ends(&ends, &p.insert, s.strip_ends);
            // The tip grows along (Cable Grow): the strip scales with the
            // free length; the hidden part inside the sheath doesn't count.
            if !stripped.is_empty() {
                cl = refine_ends(&cl, &stripped);
            }
            h_at = [
                cl.s[1] - cl.s[0],
                cl.s[cl.s.len() - 1] - cl.s[cl.s.len() - 2],
            ];
            let hidden: f64 = p
                .insert
                .iter()
                .flatten()
                .map(|ins| CORE_DEPTH * depth.get(ins).copied().unwrap_or(0.))
                .sum();
            let avail = (cl.length - hidden).max(0.);
            for &e in &stripped {
                strip_of[e] = s.strip_length.min(GROW_STRIP * avail);
            }
            let short: Vec<usize> = stripped
                .iter()
                .copied()
                .filter(|&e| strip_of[e] <= 1.5 * h_at[e])
                .collect();
            if !short.is_empty() && avail > 4. * s.strip_length {
                let worst = short.iter().map(|&e| h_at[e]).fold(0., f64::max);
                geo.notes.push(format!(
                    "Path {}: Strip Length ({:.1} mm) is shorter than 1.5 rings at the end ({:.1} \
                     mm): raise Strip Length or Subdivide",
                    p.index(),
                    1e3 * s.strip_length,
                    1.5e3 * worst
                ));
            }
            stripped.retain(|e| !short.contains(e));
        }
        if !stripped.is_empty() {
            // The insulation ends strip_of[e] before each end: the same
            // ring count over the shorter arc (fixed topology).
            let s0 = if stripped.contains(&0) {
                strip_of[0]
            } else {
                0.
            };
            let s1 = cl.length
                - if stripped.contains(&1) {
                    strip_of[1]
                } else {
                    0.
                };
            let iso = Centerline::from_samples(&cable_strands::resample_like(&cl, s0, s1));
            for &e in &stripped {
                ends[e] = End::Mouth;
                walls[e] = Some(1. - 1.02 * s.conductor_ratio);
            }
            let dpt = [0, 1].map(|e| {
                if stripped.contains(&e) {
                    (2. * h_at[e]).min(0.4 * strip_of[e])
                } else {
                    depth.get(&(pi, e)).copied().unwrap_or(0.)
                }
            });
            tube(&mut geo, p.index(), &iso, s, &sides, ends, dpt, walls);
            let prof = match &sides {
                Sides::Profile(p) => Some(p.clone()),
                Sides::Round(_) => None,
            };
            for &e in &stripped {
                emit_strip(
                    &mut geo,
                    p.index(),
                    &cl,
                    s,
                    e,
                    h_at[e],
                    strip_of[e],
                    prof.as_ref(),
                );
            }
        } else {
            let dpt = [0, 1].map(|e| depth.get(&(pi, e)).copied().unwrap_or(0.));
            tube(&mut geo, p.index(), &cl, s, &sides, ends, dpt, [None; 2]);
        }
    }

    if !fallback.is_empty() {
        let ids: Vec<String> = fallback.iter().take(5).map(ToString::to_string).collect();
        geo.notes.push(format!(
            "Up Vector is almost parallel to the start of path {}: the frame may jump over time \
             there (change Up Vector)",
            ids.join(", ")
        ));
    }
    if geo.moved > 0 {
        geo.notes.push(format!(
            "{} duplicate point(s) offset slightly (point count stays fixed)",
            geo.moved
        ));
    }
    if let Some((ratio, k, pos)) = geo.worst_bend {
        geo.notes.push(format!(
            "Tight bend in path {k} at ({:.1}, {:.1}, {:.1}) mm: neighbouring rings overlap \
             (r tan(θ/2) = {ratio:.1} × h/2). Increase Subdivide or reduce the radius",
            1e3 * pos.x,
            1e3 * pos.y,
            1e3 * pos.z
        ));
    }
    let limit = turn_limit(s.kind);
    if geo.worst_turn > limit {
        geo.notes.push(format!(
            "Up to {:.0} degrees tangent turn per ring (guideline {limit:.0}): increase Subdivide",
            geo.worst_turn
        ));
    }
    let rings: Vec<String> = geo.rings.iter().map(ToString::to_string).collect();
    geo.report
        .push(format!("Rings per tube: {}", rings.join(", ")));
    geo
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: DVec3, to: DVec3, n: usize, r: f64) -> CablePath {
        CablePath {
            points: (0..n)
                .map(|i| from + (to - from) * i as f64 / (n - 1) as f64)
                .collect(),
            radius: vec![r; n],
            normals: None,
            subdivide: None,
        }
    }

    /// The signed volume of a closed polygon soup (triangle fans).
    fn volume(g: &Geometry) -> f64 {
        let mut v = 0.;
        for p in &g.polys {
            let a = g.points[p[0] as usize];
            for k in 1..p.len() - 1 {
                let (b, c) = (g.points[p[k] as usize], g.points[p[k + 1] as usize]);
                v += a.dot(b.cross(c)) / 6.;
            }
        }
        v
    }

    #[test]
    fn a_straight_cable_is_a_closed_outward_tube() {
        let s = Settings::default().checked();
        let g = build(&[line(DVec3::ZERO, DVec3::new(0., 0., 0.1), 5, 0.003)], &s);
        assert!(!g.polys.is_empty());
        let v = volume(&g);
        let ideal = std::f64::consts::PI * 0.003f64.powi(2) * 0.1;
        assert!(v > 0., "faces point out");
        assert!((v - ideal).abs() / ideal < 0.05, "{v} vs {ideal}");
        assert!(
            g.polys
                .iter()
                .all(|p| p.iter().all(|&i| (i as usize) < g.points.len()))
        );
    }

    #[test]
    fn the_topology_is_fixed_whatever_the_pose() {
        let s = Settings::default().checked();
        let a = build(&[line(DVec3::ZERO, DVec3::new(0., 0., 0.1), 6, 0.002)], &s);
        let mut bent = line(DVec3::ZERO, DVec3::new(0., 0., 0.1), 6, 0.002);
        for (i, p) in bent.points.iter_mut().enumerate() {
            p.x += 0.01 * (i as f64).powi(2);
        }
        let b = build(&[bent], &s);
        assert_eq!(a.points.len(), b.points.len());
        assert_eq!(a.polys, b.polys);
    }

    #[test]
    fn a_sheath_with_wires_builds_a_mouth_and_numbers_the_cores() {
        let s = Settings::default().checked();
        let end = DVec3::new(0., 0., 0.1);
        let paths = vec![
            line(DVec3::ZERO, end, 5, 0.004),
            line(end, DVec3::new(0.02, 0., 0.16), 5, 0.001),
            line(end, DVec3::new(-0.02, 0., 0.16), 5, 0.001),
        ];
        let g = build(&paths, &s);
        assert_eq!(g.cores.get(&1), Some(&(0, 1)));
        assert_eq!(g.cores.get(&2), Some(&(0, 2)));
        assert!(
            g.report.iter().any(|r| r.contains("sheath")),
            "{:?}",
            g.report
        );
        assert!(!g.slot_suggestion.is_empty());
        assert!(g.poly_path.contains(&1) && g.poly_path.contains(&2));
    }

    #[test]
    fn stripped_ends_get_conductors_and_strands() {
        let mut s = Settings {
            strip_ends: StripMode::FreeEnds,
            ..Default::default()
        }
        .checked();
        let g = build(&[line(DVec3::ZERO, DVec3::new(0., 0., 0.1), 8, 0.002)], &s);
        assert!(g.poly_elem.contains(&ELEM_CONDUCTOR));
        let coarse = g.polys.len();
        s.strand_detail = 1;
        let g = build(&[line(DVec3::ZERO, DVec3::new(0., 0., 0.1), 8, 0.002)], &s);
        assert!(g.polys.len() > coarse);
    }

    #[test]
    fn a_profiled_cable_closes_with_triangles() {
        let prof = crate::cable_profiles::Profile::new(
            crate::cable_profiles::ProfileKind::FlatOval,
            16,
            2.,
            0.3,
            1,
            0.,
            None,
        )
        .unwrap();
        let s = Settings {
            profile: Some(Arc::new(prof)),
            ..Default::default()
        }
        .checked();
        let g = build(&[line(DVec3::ZERO, DVec3::new(0., 0., 0.1), 5, 0.002)], &s);
        assert!(g.polys.iter().any(|p| p.len() == 3));
        assert_eq!(g.profiled, vec![0]);
        assert!(volume(&g) > 0.);
    }

    #[test]
    fn subdivision_output_keeps_quads() {
        let s = Settings {
            kind: OutputKind::CatmullClark,
            ..Default::default()
        }
        .checked();
        let g = build(&[line(DVec3::ZERO, DVec3::new(0., 0., 0.1), 5, 0.002)], &s);
        assert!(g.polys.iter().all(|p| p.len() == 4));
    }
}
