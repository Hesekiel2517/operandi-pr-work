// Index loops over parallel arrays, as in the kit.
#![allow(clippy::needless_range_loop)]
//! Cable Sim's pins and colliders.
//!
//! Ported from qkCableKit `libs/qkcable/pins.py` and `collider.py` (MIT,
//! Copyright (c) 2026 Leonard Billeke; notice in
//! `docs/licenses/qkcablekit/LICENSE`). Transforms are column-convention
//! affine matrices here (world = M · local); the kit writes rows.
//!
//! Pins: small parts first (a clamp beats the housing whose box also holds
//! the end), then the distance to a part's surface within the tolerance.
//! The whole inserted piece of the cable is pinned, so the exit direction
//! comes out right by itself.
//!
//! Colliders: no distance grid, the surface is sampled densely (spacing
//! r/2) and hashed into cells; the nearest samples give distance and
//! normal at once. Unsigned, so open thin shells work.
use crate::cable_sim_newton::Contacts;
use crate::cable_sim_rod::{RodSystem, quat};
use glam::{DMat3, DMat4, DVec3};
use std::collections::{HashMap, HashSet};

/// The inverse of an affine matrix; a flattened one (scale 0) gets a
/// pseudo-inverse that maps the flat axis to 0.
pub fn safe_inv(m: DMat4) -> DMat4 {
    if m.determinant().abs() > 1e-300 {
        return m.inverse();
    }
    let a = DMat3::from_mat4(m);
    // Pseudo-inverse via the normal equations on the non-zero axes.
    let ata = a.transpose() * a;
    let mut inv = DMat3::ZERO;
    if ata.determinant().abs() > 1e-300 {
        inv = ata.inverse() * a.transpose();
    } else {
        for (i, c) in [a.x_axis, a.y_axis, a.z_axis].into_iter().enumerate() {
            let l2 = c.length_squared();
            if l2 > 1e-300 {
                let row = c / l2;
                let mut cols = inv.to_cols_array_2d();
                for (j, col) in cols.iter_mut().enumerate() {
                    col[i] = row[j];
                }
                inv = DMat3::from_cols_array_2d(&cols);
            }
        }
    }
    let t = -(inv * m.w_axis.truncate());
    DMat4::from_cols(
        inv.x_axis.extend(0.),
        inv.y_axis.extend(0.),
        inv.z_axis.extend(0.),
        t.extend(1.),
    )
}

/// True when the matrix maps a volume to (almost) nothing.
pub fn is_degenerate(m: DMat4) -> bool {
    let a = DMat3::from_mat4(m);
    if !a.is_finite() {
        return true;
    }
    let axes = [a.x_axis, a.y_axis, a.z_axis];
    let scale: Vec<f64> = axes.iter().map(|c| c.length()).collect();
    if scale.iter().any(|&s| s < 1e-9) {
        return true;
    }
    let n = DMat3::from_cols(axes[0] / scale[0], axes[1] / scale[1], axes[2] / scale[2]);
    n.determinant().abs() < 1e-6
}

/// Elementwise blend of two poses (rigid enough between neighbouring
/// samples; rotations are taken out cleanly by Gram-Schmidt later).
pub fn lerp_pose(a: DMat4, b: DMat4, u: f64) -> DMat4 {
    a + (b - a) * u
}

/// The pose at fractional sample `f` of a per-sample list.
pub fn pose_at(list: &[DMat4], f: f64) -> DMat4 {
    let n = list.len().saturating_sub(1);
    if n == 0 {
        return list.first().copied().unwrap_or(DMat4::IDENTITY);
    }
    let f = f.clamp(0., n as f64);
    let k = (f as usize).min(n - 1);
    lerp_pose(list[k], list[(k + 1).min(n)], f - k as f64)
}

fn rows_of(m: DMat3) -> [[f64; 3]; 3] {
    let c = m.to_cols_array_2d();
    [
        [c[0][0], c[1][0], c[2][0]],
        [c[0][1], c[1][1], c[2][1]],
        [c[0][2], c[1][2], c[2][2]],
    ]
}

/// Points on triangles `tris` of `v`, at most `spacing` apart, thinned to
/// one per cube of half the spacing. Coarsens the spacing until the count
/// fits `max_points`. Returns (points, spacing used).
pub fn sample_triangles(
    v: &[DVec3],
    tris: &[[usize; 3]],
    spacing: f64,
    max_points: usize,
) -> (Vec<DVec3>, f64) {
    let mut spacing = spacing.max(1e-9);
    if tris.is_empty() {
        return (Vec::new(), spacing);
    }
    let edge: Vec<f64> = tris
        .iter()
        .map(|t| {
            let (a, b, c) = (v[t[0]], v[t[1]], v[t[2]]);
            (b - a).length().max((c - b).length()).max((a - c).length())
        })
        .collect();
    let mut levels: Vec<usize>;
    loop {
        levels = edge
            .iter()
            .map(|e| (e / spacing).ceil().clamp(1., 2000.) as usize)
            .collect();
        let total: usize = levels.iter().map(|n| (n + 1) * (n + 2) / 2).sum();
        if total <= max_points {
            break;
        }
        spacing *= 1.5;
    }
    let cube = 0.5 * spacing;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (t, &n) in tris.iter().zip(&levels) {
        let (a, b, c) = (v[t[0]], v[t[1]], v[t[2]]);
        for i in 0..=n {
            for j in 0..=n - i {
                let p = a + (b - a) * (i as f64 / n as f64) + (c - a) * (j as f64 / n as f64);
                let key = (
                    (p.x / cube).floor() as i64,
                    (p.y / cube).floor() as i64,
                    (p.z / cube).floor() as i64,
                );
                if seen.insert(key) {
                    out.push(p);
                }
            }
        }
    }
    (out, spacing)
}

const KMAX: usize = 256;

/// A rigid collider: surface samples hashed into cells, in its own space.
pub struct PointCollider {
    pub name: String,
    cell: f64,
    spacing: f64,
    pub points: Vec<DVec3>,
    cells: HashMap<[i64; 3], Vec<u32>>,
}

impl PointCollider {
    pub fn new(name: String, points: Vec<DVec3>, cell: f64, spacing: f64) -> Self {
        let mut cells: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        for (i, p) in points.iter().enumerate() {
            let list = cells.entry(Self::key(*p, cell)).or_default();
            if list.len() < KMAX {
                list.push(i as u32);
            }
        }
        Self {
            name,
            cell,
            spacing,
            points,
            cells,
        }
    }
    fn key(p: DVec3, cell: f64) -> [i64; 3] {
        [
            (p.x / cell).floor() as i64,
            (p.y / cell).floor() as i64,
            (p.z / cell).floor() as i64,
        ]
    }

    /// Distance and direction to the surface from `x` (local space); ∞
    /// when nothing lies within one cell. A weighted mean over the samples
    /// barely farther than the nearest gives a normal that stands straight
    /// on a plane, so the solver doesn't jitter sideways.
    pub fn query(&self, x: DVec3) -> (f64, DVec3) {
        let base = Self::key(x, self.cell);
        let mut near: Vec<(DVec3, f64)> = Vec::new();
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    if let Some(list) = self.cells.get(&[base[0] + i, base[1] + j, base[2] + k]) {
                        for &p in list {
                            let d = x - self.points[p as usize];
                            near.push((d, d.length()));
                        }
                    }
                }
            }
        }
        let d_min = near.iter().map(|n| n.1).fold(f64::INFINITY, f64::min);
        if !d_min.is_finite() {
            return (f64::INFINITY, DVec3::ZERO);
        }
        let rho = (d_min * d_min + (2. * self.spacing).powi(2)).sqrt();
        let span = (rho - d_min).max(1e-30);
        let weight = |dist: f64| (1. - (dist - d_min) / span).max(0.);
        let mut acc = DVec3::ZERO;
        for &(d, dist) in &near {
            acc += weight(dist) * d / dist.max(1e-30);
        }
        let norm = acc.length();
        if norm <= 1e-12 {
            return (d_min, DVec3::ZERO);
        }
        let dir = acc / norm;
        let (mut num, mut den) = (0., 0.);
        for &(d, dist) in &near {
            let w = weight(dist);
            num += w * d.dot(dir);
            den += w;
        }
        (
            if den > 0. {
                num / den.max(1e-30)
            } else {
                d_min
            },
            dir,
        )
    }
}

/// All colliders with their motion per sample: `motion[c][k]` takes the
/// collider's points (stored in world space at the rest sample) to sample k.
pub struct ColliderScene {
    pub colliders: Vec<PointCollider>,
    pub motion: Vec<Vec<DMat4>>,
    pub skin: f64,
    current: Vec<DMat4>,
    previous: Vec<DMat4>,
    inv: Vec<DMat4>,
    /// Per row of the last [`ColliderScene::contacts`]: the nearest collider.
    pub which: Vec<isize>,
}

impl ColliderScene {
    pub fn new(
        colliders: Vec<PointCollider>,
        motion: Vec<Vec<DMat4>>,
        skin: f64,
        rest: usize,
    ) -> Self {
        let current: Vec<DMat4> = motion.iter().map(|m| m[rest.min(m.len() - 1)]).collect();
        Self {
            inv: current.iter().map(|&m| safe_inv(m)).collect(),
            previous: current.clone(),
            current,
            colliders,
            motion,
            skin,
            which: Vec::new(),
        }
    }

    pub fn set_pose(&mut self, k: f64) {
        self.previous = std::mem::take(&mut self.current);
        self.current = self.motion.iter().map(|m| pose_at(m, k)).collect();
        self.inv = self.current.iter().map(|&m| safe_inv(m)).collect();
    }

    /// Per point: φ = distance − (radius + skin), the world normal and the
    /// raw distance, over all colliders. `ignore[c]` masks points that
    /// may not touch collider c (a pinned end inside its own part).
    pub fn contacts(
        &mut self,
        x: &[DVec3],
        radius: &[f64],
        ignore: Option<&[Option<Vec<bool>>]>,
    ) -> (Vec<f64>, Vec<DVec3>, Vec<f64>) {
        let n = x.len();
        let mut normal = vec![DVec3::ZERO; n];
        let mut dist = vec![f64::INFINITY; n];
        let mut which = vec![-1isize; n];
        for (c, col) in self.colliders.iter().enumerate() {
            let m = self.current[c];
            let scale = DMat3::from_mat4(m).determinant().abs().cbrt();
            let mask = ignore.and_then(|g| g[c].as_ref());
            for i in 0..n {
                if mask.is_some_and(|m| m[i]) {
                    continue;
                }
                let (d, dir) = col.query(self.inv[c].transform_point3(x[i]));
                let d = d * scale;
                if d < dist[i] {
                    if d.is_finite() && d > 1e-12 {
                        normal[i] = m.transform_vector3(dir).normalize_or_zero();
                    }
                    if d.is_finite() {
                        which[i] = c as isize;
                    }
                    dist[i] = d;
                }
            }
        }
        let phi = (0..n).map(|i| dist[i] - (radius[i] + self.skin)).collect();
        self.which = which;
        (phi, normal, dist)
    }

    /// Carries touching points along with their collider from the previous
    /// to the current pose: static friction against a moving collider, and
    /// the best guard against tunnelling (a closing lid pushes the cable).
    pub fn carry(&self, x: &mut [DVec3], which: &[isize], mask: &[bool]) {
        for i in 0..x.len() {
            if mask[i] && which[i] >= 0 {
                let c = which[i] as usize;
                x[i] = self.current[c]
                    .transform_point3(safe_inv(self.previous[c]).transform_point3(x[i]));
            }
        }
    }

    /// The largest move of a collider's box corner between two samples.
    pub fn motion_between(&self, k0: f64, k1: f64) -> f64 {
        let mut worst: f64 = 0.;
        for (col, list) in self.colliders.iter().zip(&self.motion) {
            if col.points.is_empty() {
                continue;
            }
            let (lo, hi) = bounds(&col.points);
            let n = list.len() - 1;
            let a = list[(k0.clamp(0., n as f64)).round() as usize];
            let b = list[(k1.clamp(0., n as f64)).round() as usize];
            for c in corners(lo, hi) {
                worst = worst.max((b.transform_point3(c) - a.transform_point3(c)).length());
            }
        }
        worst
    }

    /// The solver's contacts for the particles and segment midpoints.
    pub fn rod_contacts(
        &mut self,
        s: &RodSystem,
        ignore_p: Option<&[Option<Vec<bool>>]>,
        ignore_m: Option<&[Option<Vec<bool>>]>,
    ) -> Contacts {
        let (phi_p, n_p, _) = self.contacts(&s.x, &s.radius, ignore_p);
        let mid: Vec<DVec3> = s
            .seg
            .iter()
            .map(|g| 0.5 * (s.x[g[0]] + s.x[g[1]]))
            .collect();
        let seg_r: Vec<f64> = s
            .seg
            .iter()
            .map(|g| 0.5 * (s.radius[g[0]] + s.radius[g[1]]))
            .collect();
        let which = std::mem::take(&mut self.which);
        let (phi_m, n_m, _) = self.contacts(&mid, &seg_r, ignore_m);
        self.which = which;
        Contacts {
            phi_p,
            n_p,
            phi_m,
            n_m,
        }
    }
}

pub fn bounds(p: &[DVec3]) -> (DVec3, DVec3) {
    p.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &q| (lo.min(q), hi.max(q)),
    )
}
pub fn corners(lo: DVec3, hi: DVec3) -> [DVec3; 8] {
    let mut out = [DVec3::ZERO; 8];
    for (i, o) in out.iter_mut().enumerate() {
        *o = DVec3::new(
            if i & 4 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 1 == 0 { lo.z } else { hi.z },
        );
    }
    out
}

/// A possible pin part: an item's box in its own space, its pose at the
/// rest sample, and (for meshes) its points and triangles in local space.
pub struct Candidate {
    pub item: u64,
    pub name: String,
    pub bbox_min: DVec3,
    pub bbox_max: DVec3,
    pub m: DMat4,
    inv: DMat4,
    pub points: Vec<DVec3>,
    pub tris: Vec<[usize; 3]>,
    /// Not a mesh (a locator): its box is the point at its centre.
    pub is_locator: bool,
}

impl Candidate {
    pub fn new(
        item: u64,
        name: String,
        points: Vec<DVec3>,
        tris: Vec<[usize; 3]>,
        m: DMat4,
    ) -> Self {
        let is_locator = points.is_empty();
        let (lo, hi) = if is_locator {
            (DVec3::ZERO, DVec3::ZERO)
        } else {
            bounds(&points)
        };
        Self {
            item,
            name,
            bbox_min: lo,
            bbox_max: hi,
            m,
            inv: safe_inv(m),
            points,
            tris,
            is_locator,
        }
    }
    pub fn to_local(&self, p: DVec3) -> DVec3 {
        self.inv.transform_point3(p)
    }
    pub fn to_world(&self, p: DVec3) -> DVec3 {
        self.m.transform_point3(p)
    }
    fn mean_scale(&self) -> f64 {
        let a = DMat3::from_mat4(self.m);
        ((a.x_axis.length() + a.y_axis.length() + a.z_axis.length()) / 3.).max(1e-12)
    }
    /// Whether world point `p` lies in the box, grown by `margin` (world).
    pub fn inside(&self, p: DVec3, margin: f64) -> bool {
        let l = self.to_local(p);
        let m = margin / self.mean_scale();
        l.cmpge(self.bbox_min - m).all() && l.cmple(self.bbox_max + m).all()
    }
    pub fn diagonal_world(&self) -> f64 {
        (self.to_world(self.bbox_max) - self.to_world(self.bbox_min)).length()
    }
    pub fn volume(&self) -> f64 {
        (self.bbox_max - self.bbox_min)
            .max(DVec3::splat(1e-9))
            .element_product()
    }
    /// Surface samples within `reach` of world point `end`, in world space.
    fn surface(&self, end: DVec3, reach: f64) -> Vec<DVec3> {
        if self.tris.is_empty() {
            return Vec::new();
        }
        let scale = DMat3::from_mat4(self.m)
            .determinant()
            .abs()
            .cbrt()
            .max(1e-12);
        let loc = self.to_local(end);
        let pad = 1.5 * reach / scale;
        let near: Vec<[usize; 3]> = self
            .tris
            .iter()
            .filter(|t| {
                let (lo, hi) = bounds(&[self.points[t[0]], self.points[t[1]], self.points[t[2]]]);
                hi.cmpge(loc - pad).all() && lo.cmple(loc + pad).all()
            })
            .copied()
            .collect();
        if near.is_empty() {
            return Vec::new();
        }
        let (pts, _) = sample_triangles(
            &self.points,
            &near,
            (reach / scale / 8.).max(1e-5),
            3_000_000,
        );
        pts.into_iter()
            .filter(|p| (*p - loc).abs().max_element() <= pad)
            .map(|p| self.to_world(p))
            .collect()
    }
}

pub struct Pin {
    /// Index into the candidate list.
    pub candidate: usize,
    /// Pinned particles, from the end inward.
    pub particles: Vec<usize>,
    /// Their positions in the part's space.
    pub local_points: Vec<DVec3>,
    pub how: String,
}

/// The pin for the end `rod_ids[0]` (`rod_ids` runs from the end inward).
/// `forced`: the candidates are the user's list; the end goes to the
/// nearest of them, with no tolerance.
#[allow(clippy::too_many_arguments)]
pub fn find_pin(
    rod_ids: &[usize],
    x: &[DVec3],
    radius: f64,
    cable_length: f64,
    candidates: &[Candidate],
    tolerance: f64,
    forced: bool,
    system_length: f64,
) -> Option<Pin> {
    let end = x[rod_ids[0]];
    let small_limit = 0.5 * cable_length.max(system_length);
    let mut ordered: Vec<usize> = (0..candidates.len()).collect();
    ordered.sort_by(|&a, &b| candidates[a].volume().total_cmp(&candidates[b].volume()));
    let (mut chosen, mut how, mut by_box) = (None, String::new(), false);
    if forced {
        let mut best: Option<(f64, usize)> = None;
        for &i in &ordered {
            let c = &candidates[i];
            let loc = c.to_local(end);
            let gap = (c.bbox_min - loc).max(loc - c.bbox_max).max(DVec3::ZERO);
            let d = DMat3::from_mat4(c.m).mul_vec3(gap).length();
            if best.is_none_or(|b| d < b.0 - 1e-9) {
                best = Some((d, i));
            }
        }
        if let Some((d, i)) = best {
            chosen = Some(i);
            by_box = true;
            how = format!("from the pin list, {:.1} mm from its box", 1e3 * d);
        }
    } else {
        for &i in &ordered {
            let c = &candidates[i];
            if c.diagonal_world() < small_limit && c.inside(end, tolerance + radius) {
                chosen = Some(i);
                how = "the end lies in the box of the small part".into();
                by_box = true;
                break;
            }
        }
    }
    if chosen.is_none() {
        let reach = tolerance + 2. * radius;
        let mut best: Option<(f64, usize, &str)> = None;
        for &i in &ordered {
            let c = &candidates[i];
            if !c.inside(end, reach) {
                continue;
            }
            let (mut pts, mut kind) = (c.surface(end, reach), "surface");
            if pts.is_empty() && !c.points.is_empty() {
                pts = c.points.iter().map(|&p| c.to_world(p)).collect();
                kind = "nearest vertex";
            }
            if pts.is_empty() {
                continue;
            }
            let d = pts
                .iter()
                .map(|p| (*p - end).length())
                .fold(f64::INFINITY, f64::min);
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, i, kind));
            }
        }
        if let Some((d, i, kind)) = best {
            chosen = Some(i);
            how = format!("{kind} {:.1} mm away", 1e3 * d);
        }
    }
    let chosen = chosen?;
    let c = &candidates[chosen];
    let pts: Vec<DVec3> = rod_ids.iter().map(|&i| x[i]).collect();
    let mut arc = vec![0.];
    for w in pts.windows(2) {
        arc.push(arc[arc.len() - 1] + (w[1] - w[0]).length());
    }
    let mut n = 2;
    if by_box {
        let cap = (10. * radius).min(0.15 * cable_length);
        n = 0;
        while n < rod_ids.len() && c.inside(pts[n], radius) && arc[n] <= cap {
            n += 1;
        }
    }
    let n = n
        .max(2)
        .min((rod_ids.len() / 3).max(2))
        .min(rod_ids.len() - 1);
    let particles = rod_ids[..n].to_vec();
    Some(Pin {
        candidate: chosen,
        local_points: particles.iter().map(|&i| c.to_local(x[i])).collect(),
        how: format!("{how}, {n} particle(s) ({:.1} mm) pinned", 1e3 * arc[n - 1]),
        particles,
    })
}

/// Pinned segments of a pin and their rest frames.
pub struct PinSegments {
    pub segs: Vec<usize>,
    pub q_open: Vec<crate::cable_sim_rod::Q>,
}

/// Fixes the pins' particles and the segments between them.
pub fn apply_pins(s: &mut RodSystem, pins: &[Pin]) -> Vec<PinSegments> {
    let mut out = Vec::new();
    for pin in pins {
        let members: HashSet<usize> = pin.particles.iter().copied().collect();
        for &i in &members {
            s.pin_particle(i);
        }
        let segs: Vec<usize> = (0..s.seg.len())
            .filter(|&j| members.contains(&s.seg[j][0]) && members.contains(&s.seg[j][1]))
            .collect();
        for &j in &segs {
            s.pin_segment(j);
        }
        out.push(PinSegments {
            q_open: segs.iter().map(|&j| s.q[j]).collect(),
            segs,
        });
    }
    out
}

/// Places the pinned particles and segments at fractional sample `f`.
/// `poses[i]` holds pin i's part pose per sample; `rest` is the sample
/// the cable was drawn in.
pub fn place_pins(
    s: &mut RodSystem,
    pins: &[Pin],
    segs: &[PinSegments],
    poses: &[Vec<DMat4>],
    rest: usize,
    f: f64,
) {
    for (i, pin) in pins.iter().enumerate() {
        let m = pose_at(&poses[i], f);
        for (&p, &l) in pin.particles.iter().zip(&pin.local_points) {
            s.x[p] = m.transform_point3(l);
        }
        if segs[i].segs.is_empty() {
            continue;
        }
        let rel = DMat3::from_mat4(m) * DMat3::from_mat4(safe_inv(poses[i][rest]));
        let q_rel = quat::from_matrix(rows_of(rel));
        for (&j, &q0) in segs[i].segs.iter().zip(&segs[i].q_open) {
            s.q[j] = quat::normalize(quat::mul(q_rel, q0));
        }
    }
}

/// Arc length distance of every particle to the nearest of `sources`
/// (Dijkstra).
fn graph_distance(s: &RodSystem, sources: &[usize]) -> Vec<f64> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;
    let mut nbr = vec![Vec::new(); s.x.len()];
    for (g, &l) in s.seg.iter().zip(&s.l) {
        nbr[g[0]].push((g[1], l));
        nbr[g[1]].push((g[0], l));
    }
    let mut dist = vec![f64::INFINITY; s.x.len()];
    // Distances are finite and non-negative: their bits order like them.
    let mut heap = BinaryHeap::new();
    for &i in sources {
        dist[i] = 0.;
        heap.push(Reverse((0f64.to_bits(), i)));
    }
    while let Some(Reverse((d, i))) = heap.pop() {
        let d = f64::from_bits(d);
        if d > dist[i] {
            continue;
        }
        for &(j, l) in &nbr[i] {
            if d + l < dist[j] {
                dist[j] = d + l;
                heap.push(Reverse((dist[j].to_bits(), j)));
            }
        }
    }
    dist
}

/// The Goal morph's target per particle at fractional sample k. The
/// offset `delta` is given in the drawn pose ("move this piece 2 cm to the
/// left") and travels with the cable: every particle follows the pins'
/// rigid motions, weighted by arc length distance (closer is stronger),
/// and its offset turns with them. A particle no pin reaches keeps its
/// drawn place plus the offset.
pub fn goal_targets(
    s: &RodSystem,
    pins: &[Pin],
    poses: &[Vec<DMat4>],
    rest: usize,
    delta: &[DVec3],
) -> impl Fn(f64) -> Vec<DVec3> + use<> {
    let p = s.x.len();
    let goal: Vec<DVec3> = s.x_rest.iter().zip(delta).map(|(x, d)| *x + *d).collect();
    let mut w: Vec<Vec<f64>> = pins
        .iter()
        .map(|pin| {
            graph_distance(s, &pin.particles)
                .into_iter()
                .map(|d| 1. / (d + 1e-6))
                .collect()
        })
        .collect();
    for i in 0..p {
        let sum: f64 = w.iter().map(|wb| wb[i]).sum();
        for wb in &mut w {
            wb[i] /= sum.max(1e-30);
        }
    }
    let rel: Vec<(Vec<DMat4>, DMat4)> = poses
        .iter()
        .map(|list| (list.clone(), safe_inv(list[rest.min(list.len() - 1)])))
        .collect();
    move |kf: f64| {
        let mut out = vec![DVec3::ZERO; p];
        let mut reached = vec![0.; p];
        for (b, (list, inv_rest)) in rel.iter().enumerate() {
            let m = pose_at(list, kf) * *inv_rest;
            for i in 0..p {
                out[i] += w[b][i] * m.transform_point3(goal[i]);
                reached[i] += w[b][i];
            }
        }
        for i in 0..p {
            if reached[i] <= 0. {
                out[i] = goal[i];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_reports_its_distance_and_normal() {
        let v = vec![
            DVec3::new(-1., 0., -1.),
            DVec3::new(1., 0., -1.),
            DVec3::new(1., 0., 1.),
            DVec3::new(-1., 0., 1.),
        ];
        let (pts, spacing) = sample_triangles(&v, &[[0, 1, 2], [0, 2, 3]], 0.01, 3_000_000);
        let col = PointCollider::new("floor".into(), pts, 0.03, spacing);
        let (d, n) = col.query(DVec3::new(0.123, 0.02, -0.311));
        assert!((d - 0.02).abs() < 1e-3, "{d}");
        assert!((n - DVec3::Y).length() < 1e-2, "{n}");
        assert!(col.query(DVec3::new(0., 0.5, 0.)).0.is_infinite());
    }

    #[test]
    fn a_singular_matrix_still_inverts_its_live_axes() {
        let m = DMat4::from_scale(DVec3::new(2., 0., 1.));
        assert!(is_degenerate(m));
        let p = safe_inv(m).transform_point3(DVec3::new(4., 3., 1.));
        assert!((p - DVec3::new(2., 0., 1.)).length() < 1e-12, "{p}");
    }
}
