//! Cable Geometry's input preparation: radii, subdivision, wire radius,
//! junction radii and degenerate paths.
//!
//! Ported from qkCableKit `libs/qkcable/geo/inputs.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
use crate::cable_build::CablePath;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// How a radius map's values are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RadiusMode {
    /// The value in millimetres (150% = 1.5 mm).
    #[default]
    Millimetres,
    /// The value times the Radius setting.
    Factor,
}

/// Radius per point in metres: points without a map value (or ≤ 0) take
/// `channel_radius`.
pub fn radii(raw: &[Option<f64>], mode: RadiusMode, channel_radius: f64) -> Vec<f64> {
    raw.iter()
        .map(|v| match *v {
            Some(v) if v > 0. => match mode {
                RadiusMode::Factor => v * channel_radius,
                RadiusMode::Millimetres => v / 1000.,
            },
            _ => channel_radius,
        })
        .collect()
}

/// The subdivision factor that keeps every ring's turn under
/// `max_turn_deg`, 1 to `cap`.
pub fn auto_subdivide(points: &[DVec3], max_turn_deg: f64, cap: usize) -> usize {
    if points.len() < 3 {
        return 1;
    }
    let d: Vec<DVec3> = points
        .windows(2)
        .map(|w| w[1] - w[0])
        .filter(|d| d.length() > 1e-12)
        .map(DVec3::normalize)
        .collect();
    if d.len() < 2 {
        return 1;
    }
    let turn = d
        .windows(2)
        .map(|w| w[0].dot(w[1]).clamp(-1., 1.).acos().to_degrees())
        .fold(0., f64::max);
    ((turn / max_turn_deg - 1e-9).ceil() as i64).clamp(1, cap as i64) as usize
}

/// (distance, arc position from the start, arc length) of the closest
/// point on the polyline.
fn closest_on_polyline(point: DVec3, pts: &[DVec3]) -> (f64, f64, f64) {
    let mut best = (f64::INFINITY, 0.);
    let mut before = 0.;
    for w in pts.windows(2) {
        let ab = w[1] - w[0];
        let ll = ab.dot(ab);
        let t = ((point - w[0]).dot(ab) / ll.max(1e-300)).clamp(0., 1.);
        let d = (w[0] + t * ab - point).length();
        let seg = ll.sqrt();
        if d < best.0 {
            best = (d, before + t * seg);
        }
        before += seg;
    }
    (best.0, best.1, before)
}

fn median(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        0.
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

/// A sheath with wires without a radius map: paths branching off another
/// path get `wire_radius`, so the topology sees thinner wires. Returns the
/// paths that became wires.
pub fn assign_wire_radius(paths: &mut [CablePath], wire_radius: f64) -> Vec<usize> {
    let n = paths.len();
    if n < 2 || wire_radius <= 0. {
        return Vec::new();
    }
    let rad: Vec<f64> = paths.iter().map(|p| median(&p.radius)).collect();
    let length: Vec<f64> = paths
        .iter()
        .map(|p| p.points.windows(2).map(|w| (w[1] - w[0]).length()).sum())
        .collect();
    let tol = |i: usize, j: usize| (0.25 * rad[i].min(rad[j])).max(1e-6);
    let ends: Vec<(usize, usize)> = (0..n)
        .filter(|&i| paths[i].points.len() >= 2)
        .flat_map(|i| [(i, 0), (i, 1)])
        .collect();
    let where_ = |e: (usize, usize)| {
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
    for x in 0..ends.len() {
        for y in x + 1..ends.len() {
            let ((i, _), (j, _)) = (ends[x], ends[y]);
            if i != j && (where_(ends[x]) - where_(ends[y])).length() <= tol(i, j) {
                let (a, b) = (find(&mut parent, ends[x]), find(&mut parent, ends[y]));
                parent.insert(a, b);
            }
        }
    }
    let mut groups: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    for &e in &ends {
        let r = find(&mut parent, e);
        groups.entry(r).or_default().push(e);
    }
    let mut wires = BTreeSet::new();
    for members in groups.values() {
        let at: BTreeSet<usize> = members.iter().map(|e| e.0).collect();
        if at.len() < 3 {
            continue;
        }
        let firsts: Vec<usize> = members.iter().filter(|e| e.1 == 0).map(|e| e.0).collect();
        let lasts: Vec<usize> = members.iter().filter(|e| e.1 == 1).map(|e| e.0).collect();
        let sheath = if lasts.len() == 1 && firsts.len() == at.len() - 1 {
            lasts[0]
        } else if firsts.len() == 1 && lasts.len() == at.len() - 1 {
            firsts[0]
        } else {
            *at.iter()
                .max_by(|&&a, &&b| length[a].total_cmp(&length[b]))
                .unwrap_or(&0)
        };
        wires.extend(at.iter().copied().filter(|&i| i != sheath));
    }
    for i in 0..n {
        if paths[i].points.len() < 2 {
            continue;
        }
        let q = &paths[i].points;
        for e in [q[0], q[q.len() - 1]] {
            for (j, other) in paths.iter().enumerate() {
                if j == i || other.points.len() < 2 {
                    continue;
                }
                let (d, s, total) = closest_on_polyline(e, &other.points);
                let t = tol(i, j);
                if d <= t && t < s && s < total - t {
                    wires.insert(i);
                }
            }
        }
    }
    for &i in &wires {
        paths[i].radius = vec![wire_radius; paths[i].points.len()];
    }
    wires.into_iter().collect()
}

/// A sampled spline ends exactly on its end control points: B-splines
/// stop short of them, but junctions are snapped to exactly those points.
/// The offset blends out over the first and last control span (`span`
/// samples) with a smoothstep, leaving the end tangent's direction alone.
pub fn pin_ends(samples: &[DVec3], first: DVec3, last: DVec3, span: usize) -> Vec<DVec3> {
    let mut pts = samples.to_vec();
    let n = pts.len();
    if n < 2 {
        return pts;
    }
    let k = span.clamp(1, n - 1) as f64;
    for (end, target) in [(0, first), (n - 1, last)] {
        let d = target - samples[end];
        if !d.is_finite() || d.length() < 1e-12 {
            continue;
        }
        for (i, p) in pts.iter_mut().enumerate() {
            let dist = if end == 0 {
                i as f64
            } else {
                (n - 1 - i) as f64
            };
            let t = (dist / k).clamp(0., 1.);
            *p += (1. - t * t * (3. - 2. * t)) * d;
        }
    }
    pts
}

/// Values at the control points carried onto `n` even samples of a
/// spline, along the chord length.
pub fn chord_interp(ctrl: &[DVec3], values: &[f64], n: usize) -> Vec<f64> {
    if ctrl.len() < 2 {
        return vec![values.first().copied().unwrap_or(0.); n];
    }
    let chord = crate::cable_frames::arc_length(ctrl);
    let total = chord[chord.len() - 1];
    if total <= 0. {
        return vec![values[0]; n];
    }
    let sigma: Vec<f64> = chord.iter().map(|c| c / total).collect();
    (0..n)
        .map(|i| {
            let u = if n > 1 { i as f64 / (n - 1) as f64 } else { 0. };
            let (a, f) = crate::cable_frames::interp_index(&sigma, u);
            values[a] + (values[a + 1] - values[a]) * f
        })
        .collect()
}

/// Behind Cable Sim a wire's junction point carries the sheath radius: a
/// path end lying on a point of another path takes its neighbour's radius.
/// Returns how many ends changed.
pub fn junction_radius(paths: &mut [CablePath]) -> usize {
    const TOL: f64 = 1e-6;
    if paths.len() < 2 {
        return 0;
    }
    let all: Vec<(usize, DVec3)> = paths
        .iter()
        .enumerate()
        .flat_map(|(k, p)| p.points.iter().map(move |&q| (k, q)))
        .collect();
    let mut fixed = 0;
    for (k, p) in paths.iter_mut().enumerate() {
        let m = p.points.len();
        if m < 2 {
            continue;
        }
        for (end, nb) in [(0, 1), (m - 1, m - 2)] {
            let e = p.points[end];
            if all.iter().any(|&(o, q)| o != k && (q - e).length() <= TOL) {
                p.radius[end] = p.radius[nb];
                fixed += 1;
            }
        }
    }
    fixed
}

/// Catches degenerate paths before frames and tubes are built: points on
/// top of each other merge (under 2 µm or 2% of the smaller radius; the
/// end points stay exact), and paths shorter than `min_arc_diameters`
/// diameters drop. Cable Grow puts a piece that hasn't grown yet out as a
/// sliver, which would otherwise become a clump of rings. Returns the kept
/// paths with their input index, how many dropped and how many points
/// merged.
pub fn condition(
    paths: Vec<CablePath>,
    min_arc_diameters: f64,
) -> (Vec<(usize, CablePath)>, usize, usize) {
    let mut kept = Vec::new();
    let (mut dropped, mut merged) = (0, 0);
    for (idx, mut p) in paths.into_iter().enumerate() {
        let n = p.points.len();
        if n >= 2 {
            let eps =
                |a: usize, b: usize, p: &CablePath| (0.02 * p.radius[a].min(p.radius[b])).max(2e-6);
            let mut keep = vec![0usize];
            for i in 1..n {
                let last = keep[keep.len() - 1];
                if (p.points[i] - p.points[last]).length() < eps(i, last, &p) {
                    continue;
                }
                keep.push(i);
            }
            if keep[keep.len() - 1] != n - 1 {
                let last = keep[keep.len() - 1];
                if (p.points[n - 1] - p.points[last]).length() < eps(n - 1, last, &p)
                    && keep.len() > 1
                {
                    let l = keep.len();
                    keep[l - 1] = n - 1;
                } else {
                    keep.push(n - 1);
                }
            }
            if keep.len() != n {
                merged += n - keep.len();
                p.points = keep.iter().map(|&i| p.points[i]).collect();
                p.radius = keep.iter().map(|&i| p.radius[i]).collect();
                if let Some(nn) = &p.normals {
                    p.normals = Some(keep.iter().map(|&i| nn[i]).collect());
                }
            }
        }
        let arc: f64 = p.points.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let mean = p.radius.iter().sum::<f64>() / p.radius.len().max(1) as f64;
        if p.points.len() < 2 || arc < min_arc_diameters * 2. * mean {
            dropped += 1;
            continue;
        }
        kept.push((idx, p));
    }
    (kept, dropped, merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_values_are_millimetres_or_factors() {
        let r = radii(&[Some(1.5), None, Some(0.)], RadiusMode::Millimetres, 0.003);
        assert_eq!(r, vec![0.0015, 0.003, 0.003]);
        let r = radii(&[Some(0.5)], RadiusMode::Factor, 0.004);
        assert_eq!(r, vec![0.002]);
    }

    #[test]
    fn a_sharp_corner_asks_for_more_subdivision() {
        let p = [DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.)];
        assert_eq!(auto_subdivide(&p, 12., 8), 8);
        let p = [DVec3::ZERO, DVec3::X, DVec3::new(2., 0.1, 0.)];
        assert_eq!(auto_subdivide(&p, 12., 8), 1);
    }

    #[test]
    fn pinned_ends_land_on_the_control_points() {
        let s = [
            DVec3::new(0.1, 0., 0.),
            DVec3::new(0.5, 0., 0.),
            DVec3::new(0.9, 0., 0.),
        ];
        let p = pin_ends(&s, DVec3::ZERO, DVec3::X, 1);
        assert!((p[0] - DVec3::ZERO).length() < 1e-12);
        assert!((p[2] - DVec3::X).length() < 1e-12);
    }

    #[test]
    fn slivers_drop_and_duplicates_merge() {
        let sliver = CablePath {
            points: vec![
                DVec3::ZERO,
                DVec3::new(0., 0., 1e-7),
                DVec3::new(0., 0., 2e-7),
            ],
            radius: vec![0.002; 3],
            ..Default::default()
        };
        let good = CablePath {
            points: vec![DVec3::ZERO, DVec3::ZERO, DVec3::new(0., 0., 0.1)],
            radius: vec![0.002; 3],
            ..Default::default()
        };
        let (kept, dropped, merged) = condition(vec![sliver, good], 0.75);
        assert_eq!(dropped, 1);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].0, 1);
        assert_eq!(kept[0].1.points.len(), 2);
        assert!(merged >= 1);
    }

    #[test]
    fn branches_get_the_wire_radius() {
        let end = DVec3::new(0., 0., 0.1);
        let line = |a: DVec3, b: DVec3| CablePath {
            points: vec![a, (a + b) * 0.5, b],
            radius: vec![0.003; 3],
            ..Default::default()
        };
        let mut paths = vec![
            line(DVec3::ZERO, end),
            line(end, DVec3::new(0.02, 0., 0.15)),
            line(end, DVec3::new(-0.02, 0., 0.15)),
        ];
        assert_eq!(assign_wire_radius(&mut paths, 0.001), vec![1, 2]);
        assert_eq!(paths[1].radius[0], 0.001);
        assert_eq!(paths[0].radius[0], 0.003);
    }
}
