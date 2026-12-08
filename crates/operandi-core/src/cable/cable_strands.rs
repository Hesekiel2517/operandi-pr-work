//! Stripped ends and stranded conductors (Cable Geometry).
//!
//! Ported from qkCableKit `libs/qkcable/geo/strands.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! A wire ends Strip Length before its free end with an insulation cut (an
//! end ring like at a sheath's mouth, inner radius = conductor radius); the
//! conductor starts two rings before it, hidden inside.
//!
//! Strand Detail: Coarse is one tube of the conductor radius; Tubes is one
//! four-sided tube with caps per strand. Concentric lay 1 + 6 + 12 (+ 18):
//! Strand Count snaps to 7, 19 or 37, strand radius = conductor radius /
//! (2 × layers + 1). Randomness comes from the seed, the path and the
//! strand alone, never from positions or time: the same seed gives the
//! same strands in every pose.
use crate::cable_frames::{Centerline, Sample, arc_length, unit};
use crate::cable_topology::End;
use glam::DVec3;

/// Strand ends differ by up to 0.3 mm.
const LENGTH_JITTER: f64 = 0.0003;
/// The conductor starts this many rings before the cut.
pub const HIDE_RINGS: f64 = 2.;

fn layers(count: usize) -> &'static [usize] {
    match snap_count(count) {
        7 => &[1, 6],
        19 => &[1, 6, 12],
        _ => &[1, 6, 12, 18],
    }
}

/// Strand Count snapped to 7, 19 or 37 (nearest).
pub fn snap_count(n: usize) -> usize {
    [7usize, 19, 37]
        .into_iter()
        .min_by_key(|&k| k.abs_diff(n))
        .unwrap_or(19)
}

/// Strip Ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StripMode {
    None,
    #[default]
    FreeEnds,
    Start,
    End,
    Both,
}
impl StripMode {
    pub fn from_index(i: u32) -> Self {
        match i {
            0 => Self::None,
            2 => Self::Start,
            3 => Self::End,
            4 => Self::Both,
            _ => Self::FreeEnds,
        }
    }
}

/// Which ends are stripped: only a free end (a cap, not inside a sheath).
pub fn strip_ends(
    ends: &[End; 2],
    insert: &[Option<(usize, usize)>; 2],
    mode: StripMode,
) -> Vec<usize> {
    if mode == StripMode::None {
        return Vec::new();
    }
    (0..2)
        .filter(|&e| ends[e] == End::Cap && insert[e].is_none())
        .filter(|&e| match mode {
            StripMode::FreeEnds | StripMode::Both => true,
            StripMode::Start => e == 0,
            StripMode::End => e == 1,
            StripMode::None => false,
        })
        .collect()
}

/// The centre line on `count` points over [s0, s1] of its arc length: the
/// same point count in every pose.
pub fn resample(cl: &Centerline, s0: f64, s1: f64, count: usize) -> Vec<Sample> {
    let count = count.max(2);
    (0..count)
        .map(|i| cl.at(s0 + (s1 - s0) * i as f64 / (count - 1) as f64))
        .collect()
}

/// Like [`resample`] with the same point count, keeping the centre line's
/// own spacing mapped linearly onto [s0, s1]: dense rings stay where they
/// were (the exit bend at a sheath's mouth).
pub fn resample_like(cl: &Centerline, s0: f64, s1: f64) -> Vec<Sample> {
    let acc = arc_length(&cl.x);
    let total = acc.last().copied().unwrap_or(0.);
    if cl.x.len() < 2 || total <= 1e-12 {
        return resample(cl, s0, s1, cl.x.len());
    }
    acc.iter()
        .map(|a| cl.at(s0 + (a / total) * (s1 - s0)))
        .collect()
}

/// A small deterministic generator (SplitMix64) seeded from the seed and
/// two more numbers (the path and the strand, the guide and the tie).
pub(crate) struct Rng(u64);
impl Rng {
    pub(crate) fn new(seed: i64, rod: usize, strand: usize) -> Self {
        let mut s = Rng(seed as u64 ^ 0x9E37_79B9_7F4A_7C15);
        s.0 ^= s.next_u64().wrapping_add(rod as u64);
        s.0 ^= s.next_u64().wrapping_add((strand as u64) << 17);
        s
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(crate) fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        lo + (hi - lo) * u
    }
}

/// One strand: points, radius and the ring frame direction per point
/// (perpendicular to the helix's axis).
pub struct Strand {
    pub points: Vec<DVec3>,
    pub radius: f64,
    pub e_r: Vec<DVec3>,
}

/// The strands of a conductor piece (`piece` oriented towards the tip).
#[allow(clippy::too_many_arguments)]
pub fn strand_paths(
    piece: &[Sample],
    r_cond: f64,
    count: usize,
    lay_diameters: f64,
    jitter: f64,
    splay: f64,
    seed: i64,
    rod: usize,
) -> Vec<Strand> {
    let layers = layers(count);
    let r_s = r_cond / (2. * layers.len() as f64 + 1.);
    let pos: Vec<DVec3> = piece.iter().map(|q| q.pos).collect();
    let arc = arc_length(&pos);
    let total = arc.last().copied().unwrap_or(0.).max(1e-12);
    let lay_len = (lay_diameters * 2. * r_cond).max(1e-6);
    let mut out = Vec::new();
    let mut si = 0;
    for (j, &n_layer) in layers.iter().enumerate() {
        for k in 0..n_layer {
            let phi = std::f64::consts::TAU * k as f64 / n_layer as f64;
            let mut rng = Rng::new(seed, rod, si);
            si += 1;
            let d_phi = jitter * rng.uniform(-0.5, 0.5) * (std::f64::consts::TAU / n_layer as f64);
            let f_noise = rng.uniform(1., 2.);
            let p_noise = rng.uniform(0., std::f64::consts::TAU);
            let trim = rng.uniform(0., LENGTH_JITTER);
            let mut pts = Vec::with_capacity(piece.len());
            let mut e_r = Vec::with_capacity(piece.len());
            for (q, &s) in piece.iter().zip(&arc) {
                let b = q.tan.cross(q.nrm);
                let psi = phi + d_phi + std::f64::consts::TAU * s / lay_len;
                let e = psi.cos() * q.nrm + psi.sin() * b;
                let frac = s / total;
                let rho = 2. * j as f64 * r_s * (1. + splay * frac * frac);
                let rho = rho
                    * (1.
                        + 0.5 * jitter * (std::f64::consts::TAU * f_noise * frac + p_noise).sin());
                pts.push(q.pos + rho * e);
                e_r.push(e);
            }
            // Length jitter: the last points move closer together, the
            // count stays.
            if trim > 0. && total > 2. * trim {
                let (p0, e0) = (pts.clone(), e_r.clone());
                for (i, &s) in arc.iter().enumerate() {
                    let s = s.min(total - trim);
                    let (a, f) = crate::cable_frames::interp_index(&arc, s);
                    pts[i] = p0[a] + (p0[a + 1] - p0[a]) * f;
                    e_r[i] = unit(e0[a] + (e0[a + 1] - e0[a]) * f);
                }
            }
            out.push(Strand {
                points: pts,
                radius: r_s,
                e_r,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strand_count_snaps() {
        assert_eq!(snap_count(1), 7);
        assert_eq!(snap_count(19), 19);
        assert_eq!(snap_count(30), 37);
    }

    #[test]
    fn only_free_ends_are_stripped() {
        let ends = [End::Insert, End::Cap];
        assert_eq!(
            strip_ends(&ends, &[Some((0, 1)), None], StripMode::FreeEnds),
            vec![1]
        );
        assert!(strip_ends(&ends, &[Some((0, 1)), None], StripMode::Start).is_empty());
    }

    #[test]
    fn strands_are_the_same_every_time() {
        let x: Vec<DVec3> = (0..8)
            .map(|i| DVec3::new(0., 0., i as f64 * 0.001))
            .collect();
        let t = crate::cable_frames::tangents(&x);
        let cl = Centerline::new(x, vec![0.001; 8], t, vec![DVec3::Y; 8]);
        let piece = resample(&cl, 0., cl.length, 8);
        let a = strand_paths(&piece, 0.0005, 19, 12., 0.15, 0.2, 1, 3);
        let b = strand_paths(&piece, 0.0005, 19, 12., 0.15, 0.2, 1, 3);
        assert_eq!(a.len(), 19);
        assert_eq!(a[5].points, b[5].points);
    }
}
