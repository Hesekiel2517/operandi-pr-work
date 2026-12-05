//! Which way a `FillCull` cluster's polygons face (O8, 2026-12-04): a cone
//! round every triangle's normal, so a view can leave out a cluster whose
//! triangles all face away from it. The solid fill pipeline already drops
//! triangles facing away (gpu.rs `fill_pipeline`, `cull_mode: Back`; there
//! is no two-sided solid look), so leaving such a cluster out changes no
//! pixel: it only spares the card running its corners through the vertex
//! stage. On a closed CAD part about half the clusters face away from any
//! view.
//!
//! The test is exact for the sphere and cone it is given (no
//! approximation that could drop a cluster with one triangle facing the
//! eye), with `CONE_SLACK` added to the cone for the card's
//! single-precision placement.
use glam::{DVec3, Vec3};

/// Added to every cone's half-angle, in radians: a triangle within this
/// of edge-on may come out either way once the card has placed and
/// projected its corners in single precision. Edge-on triangles cover
/// next to no pixels, so the slack costs almost nothing.
const CONE_SLACK: f32 = 0.01;

/// Normals summing to less than this share of their count point every
/// way (a closed blob in one cluster): no cone.
const SPREAD_OUT: f32 = 1e-3;

/// A cone round a cluster's triangle normals, in the geometry's own space:
/// every normal is within the half-angle (whose cosine and sine are kept,
/// slack included) of `axis`. `cos <= 0` means no cone narrower than a
/// half space: the cluster faces both ways.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub axis: [f32; 3],
    pub cos: f32,
    pub sin: f32,
}

impl Cone {
    /// Facing every way: never left out.
    pub const ALL_WAYS: Cone = Cone {
        axis: [0., 0., 1.],
        cos: -1.,
        sin: 0.,
    };

    /// The cone round `normals` (unit length; degenerate triangles left
    /// out), widened by `CONE_SLACK`.
    pub fn round(normals: &[Vec3]) -> Cone {
        let sum: Vec3 = normals.iter().sum();
        if normals.is_empty() || sum.length() <= SPREAD_OUT * normals.len() as f32 {
            return Cone::ALL_WAYS;
        }
        let axis = sum.normalize();
        let lowest = normals
            .iter()
            .fold(1f32, |lowest, n| lowest.min(axis.dot(*n)));
        Cone::of(axis, lowest.clamp(-1., 1.).acos())
    }

    /// The cone round `cones` (each with its slack already in).
    pub fn round_cones(cones: &[Cone]) -> Cone {
        if cones.is_empty() || cones.iter().any(|c| !c.narrow()) {
            return Cone::ALL_WAYS;
        }
        let sum: Vec3 = cones.iter().map(|c| Vec3::from(c.axis)).sum();
        if sum.length() <= SPREAD_OUT * cones.len() as f32 {
            return Cone::ALL_WAYS;
        }
        let axis = sum.normalize();
        let widest = cones.iter().fold(0f32, |widest, c| {
            let apart = axis.dot(Vec3::from(c.axis)).clamp(-1., 1.).acos();
            widest.max(apart + c.sin.atan2(c.cos))
        });
        // The slack is already in each cone.
        Cone::of(axis, widest - CONE_SLACK)
    }

    /// A cone of half-angle `half` plus the slack round `axis`.
    fn of(axis: Vec3, half: f32) -> Cone {
        let half = half + CONE_SLACK;
        if !(axis.is_finite() && half < std::f32::consts::FRAC_PI_2) {
            return Cone::ALL_WAYS;
        }
        Cone {
            axis: axis.into(),
            cos: half.cos(),
            sin: half.sin(),
        }
    }

    /// Narrower than a half space.
    fn narrow(&self) -> bool {
        self.cos > 0.
    }

    /// Whether every triangle with its normal in this cone (`axis` placed
    /// in world space), and corners within `radius` of `centre`, faces
    /// away from `eye`: its plane has the eye behind it. `toward`: the
    /// way the view looks, for orthographic views (`eye` is then `None`),
    /// where every triangle is seen along it.
    pub fn faces_away(
        &self,
        axis: DVec3,
        centre: DVec3,
        radius: f64,
        eye: Option<DVec3>,
        toward: DVec3,
    ) -> bool {
        if !self.narrow() {
            return false;
        }
        let (cos, sin) = (f64::from(self.cos), f64::from(self.sin));
        // The least of n·(p - eye) over the cone's normals n and the
        // sphere's points p is |v| cos(φ + half) - radius, φ the angle
        // between the axis and v = centre - eye; it must stay above 0.
        // Orthographic: n·toward over the cone, the sphere not mattering.
        let (v, reach) = match eye {
            Some(eye) => (centre - eye, radius),
            None => (toward, 0.),
        };
        let along = axis.dot(v);
        let across = (v.length_squared() - along * along).max(0.).sqrt();
        along * cos - across * sin > reach
    }
}

/// A triangle's unit normal by its winding (counter-clockwise seen from
/// the front, as the fill pipeline's `front_face`), `None` when it has no
/// area. Worked out in double precision from the stored corners.
pub fn normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Option<Vec3> {
    let (a, b, c) = (
        Vec3::from(a).as_dvec3(),
        Vec3::from(b).as_dvec3(),
        Vec3::from(c).as_dvec3(),
    );
    let n = (b - a).cross(c - a);
    let length = n.length();
    (length > 0. && length.is_finite()).then(|| (n / length).as_vec3())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Normals spread round +Z.
    fn fan(spread: f32, count: usize) -> Vec<Vec3> {
        (0..count)
            .map(|k| {
                let turn = k as f32 / count as f32 * std::f32::consts::TAU;
                Vec3::new(
                    turn.cos() * spread.sin(),
                    turn.sin() * spread.sin(),
                    spread.cos(),
                )
            })
            .collect()
    }

    /// A cone holds every normal it was made round, and one of a
    /// cluster's cones holds every cone it was made round.
    #[test]
    fn cones_hold_their_normals() {
        for spread in [0., 0.3, 1.0, 1.4] {
            let normals = fan(spread, 12);
            let cone = Cone::round(&normals);
            assert!(cone.narrow(), "{spread}");
            let half = cone.sin.atan2(cone.cos);
            for n in &normals {
                let apart = Vec3::from(cone.axis).dot(*n).clamp(-1., 1.).acos();
                assert!(apart <= half, "{spread}: {apart} > {half}");
            }
        }
        let half_space = [Vec3::X, -Vec3::X, Vec3::Y];
        assert!(!Cone::round(&half_space).narrow(), "a half space or wider");
        assert!(!Cone::round(&[Vec3::Z, -Vec3::Z]).narrow(), "both ways");
        assert!(!Cone::round(&[]).narrow());
        let tilted: Vec<Vec3> = fan(0.2, 8)
            .into_iter()
            .map(|n| glam::Quat::from_rotation_x(0.5) * n)
            .collect();
        let cones = [Cone::round(&fan(0.3, 8)), Cone::round(&tilted)];
        let both = Cone::round_cones(&cones);
        let half = both.sin.atan2(both.cos);
        for n in fan(0.3, 8).iter().chain(&tilted) {
            assert!(Vec3::from(both.axis).dot(*n).clamp(-1., 1.).acos() <= half);
        }
        assert!(!Cone::round_cones(&[cones[0], Cone::ALL_WAYS]).narrow());
    }

    /// Facing away means facing away for every normal in the cone at
    /// every point of the sphere, tried at random; and a cone facing the
    /// eye is never left out.
    #[test]
    fn facing_away_holds_for_every_normal_and_point() {
        let mut seed = 7u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / f64::from(1u32 << 31)) * 2. - 1.
        };
        let mut away = 0;
        for _ in 0..4000 {
            let normals: Vec<Vec3> = fan(0.4 * (next() as f32 + 1.), 6)
                .into_iter()
                .map(|n| glam::Quat::from_rotation_y(next() as f32 * 3.) * n)
                .collect();
            let cone = Cone::round(&normals);
            let centre = DVec3::new(next(), next(), next()) * 3.;
            let radius = (next() + 1.) * 0.5;
            let axis = Vec3::from(cone.axis).as_dvec3();
            // Somewhere behind the cluster, give or take.
            let behind = centre - axis * (next().abs() * 8. + radius);
            let eye = behind + DVec3::new(next(), next(), next());
            if !cone.faces_away(axis, centre, radius, Some(eye), DVec3::Z) {
                continue;
            }
            away += 1;
            for n in &normals {
                for _ in 0..20 {
                    let p = centre
                        + DVec3::new(next(), next(), next()).normalize() * radius * next().abs();
                    assert!(n.as_dvec3().dot(p - eye) > 0., "a triangle faces the eye");
                }
            }
        }
        assert!(away > 100, "some clusters face away: {away}");
        // Orthographic: along the view, not toward it.
        let cone = Cone::round(&fan(0.3, 6));
        let z = DVec3::Z;
        assert!(cone.faces_away(z, DVec3::ZERO, 1., None, z));
        assert!(!cone.faces_away(z, DVec3::ZERO, 1., None, -z));
        assert!(!cone.faces_away(z, DVec3::ZERO, 1., None, DVec3::X));
    }
}
