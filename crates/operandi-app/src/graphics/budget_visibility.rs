//! Memory eviction uses the best view of each mesh. A depth read is a
//! conservative test: even one uncovered sample keeps the mesh visible.
use glam::{DMat4, DVec3};
use operandi_core::fxhash::FxHashMap;
use std::cmp::Reverse;

pub(super) const TILES: usize = 32;
/// A part spanning at most four device pixels contributes little to the picture.
const TINY_PIXELS: f64 = 4.;
/// Three distinct observations reject silhouettes that alternate while orbiting.
const STABLE: u8 = 3;

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Class {
    Outside,
    Occluded,
    Tiny,
    #[default]
    Visible,
}

#[derive(Default)]
pub(super) struct Visibility {
    history: FxHashMap<u64, Observation>,
}

#[derive(Clone, Copy)]
struct Observation {
    stable: Class,
    current: Class,
    count: u8,
    distance_key: u64,
}

impl Visibility {
    pub(super) fn class(&self, id: u64) -> Class {
        self.history.get(&id).map_or(Class::Visible, |v| v.stable)
    }

    /// Nonnegative IEEE distances sort in the same order as their bits.
    pub(super) fn distance_key(&self, id: u64) -> u64 {
        self.history
            .get(&id)
            .map_or(f64::INFINITY.to_bits(), |v| v.distance_key)
    }

    /// Protect a newly visible part immediately, even during the three
    /// observations needed to reorder it for ordinary eviction.
    pub(super) fn hidden_in_all_views(&self, id: u64) -> bool {
        self.history
            .get(&id)
            .is_some_and(|v| v.stable <= Class::Occluded && v.current <= Class::Occluded)
    }

    #[cfg(test)]
    pub(super) fn observe(&mut self, id: u64, class: Class) -> bool {
        self.observe_at(id, class, f64::INFINITY.to_bits())
    }

    fn observe_at(&mut self, id: u64, class: Class, distance: u64) -> bool {
        let v = self.history.entry(id).or_insert(Observation {
            stable: class,
            current: class,
            count: 0,
            distance_key: distance,
        });
        v.distance_key = distance;
        let previous = v.stable;
        if v.current != class {
            v.current = class;
            v.count = 0;
        }
        v.count = v.count.saturating_add(1);
        if v.count >= STABLE {
            v.stable = class;
        }
        v.stable > previous
    }

    pub(super) fn clear(&mut self) {
        self.history.clear();
    }

    pub(super) fn sample(
        &mut self,
        scene: &operandi_core::Scene,
        items: &[(u64, u64, bool)],
        keep: &std::collections::BTreeSet<u64>,
        views: &[View<'_>],
        boxed: &std::collections::BTreeSet<u64>,
    ) -> Option<u64> {
        self.history.retain(|id, _| scene.item(*id).is_some());
        if views.is_empty() {
            self.clear();
            return None;
        }
        let mut promoted = None;
        for &(id, triangles, _) in items {
            if triangles == 0 || keep.contains(&id) {
                continue;
            }
            let (class, Reverse(distance)) = scene
                .item(id)
                .and_then(|i| i.mesh.bounds())
                .and_then(|bounds| {
                    let matrix = scene.world_matrix(id).ok()?;
                    let center = matrix.transform_point3((bounds.0 + bounds.1) * 0.5);
                    views
                        .iter()
                        .map(|view| {
                            let c = view.camera;
                            let eye = DVec3::new(c[0].into(), c[1].into(), c[2].into());
                            let distance = eye.distance_squared(center);
                            (view.classify(bounds, matrix), Reverse(distance.to_bits()))
                        })
                        .max()
                })
                .unwrap_or((Class::Visible, Reverse(f64::INFINITY.to_bits())));
            if self.observe_at(id, class, distance) && boxed.contains(&id) {
                // One trade per reading. Prefer the most visible newly exposed
                // part, then the lighter one when several enter view together.
                let rank = (class, std::cmp::Reverse(triangles), std::cmp::Reverse(id));
                promoted = promoted.max(Some(rank));
            }
        }
        promoted.map(|(_, _, id)| id.0)
    }
}

pub(super) struct View<'a> {
    pub camera: &'a [f32; 24],
    pub size: [u32; 2],
    pub depth: Option<&'a [f32]>,
}

impl View<'_> {
    pub(super) fn classify(&self, (lo, hi): (DVec3, DVec3), matrix: DMat4) -> Class {
        let c = self.camera;
        let axis = |i: usize| DVec3::new(c[i].into(), c[i + 1].into(), c[i + 2].into());
        let (eye, right, up, forward) = (axis(0), axis(4), axis(8), axis(12));
        let mut min = glam::DVec2::splat(f64::INFINITY);
        let mut max = -min;
        let mut closest = f64::INFINITY;
        let mut farthest = f64::NEG_INFINITY;
        let perspective = c[18] > 0.5;
        let mut behind = 0;
        for i in 0..8 {
            let corner = DVec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let p = matrix.transform_point3(corner) - eye;
            if !p.is_finite() {
                return Class::Visible;
            }
            let z = p.dot(forward);
            if perspective && z <= f64::from(c[19]) {
                behind += 1;
                continue;
            }
            let w = if perspective { z } else { 1. };
            let ndc = glam::dvec2(
                p.dot(right) * f64::from(c[16]),
                -p.dot(up) * f64::from(c[17]),
            ) / w
                + glam::dvec2(c[7].into(), -f64::from(c[11]));
            let uv = (ndc + 1.) * 0.5;
            min = min.min(uv);
            max = max.max(uv);
            let depth = if perspective {
                1. - f64::from(c[19]) / z
            } else {
                (z + f64::from(c[3])) / f64::from(c[19])
            };
            closest = closest.min(depth);
            farthest = farthest.max(depth);
        }
        if behind == 8 {
            return Class::Outside;
        }
        if behind > 0 {
            return Class::Visible;
        }
        if min.max_element() > 1. || max.min_element() < 0. || farthest < 0. || closest > 1. {
            return Class::Outside;
        }
        if let Some(depth) = self.depth {
            let tile = |x: f64| ((x.clamp(0., 1.) * TILES as f64) as usize).min(TILES - 1);
            let x = tile(min.x)..=tile(max.x);
            // Allow for rounding in the viewport's single-precision projection.
            let near = closest as f32 - 8. * f32::EPSILON;
            if (tile(min.y)..=tile(max.y)).all(|y| x.clone().all(|x| depth[y * TILES + x] < near)) {
                return Class::Occluded;
            }
        }
        let span = (max.min(glam::DVec2::ONE) - min.max(glam::DVec2::ZERO))
            * glam::dvec2(self.size[0].into(), self.size[1].into());
        if span.max_element() <= TINY_PIXELS {
            Class::Tiny
        } else {
            Class::Visible
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> [f32; 24] {
        let mut c = [0.; 24];
        c[4] = 1.;
        c[9] = 1.;
        c[14] = 1.;
        c[16] = 1.;
        c[17] = 1.;
        c[19] = 10.;
        c
    }

    #[test]
    fn all_views_and_every_covered_depth_sample_count() {
        let c = camera();
        let mut depths = vec![0.2; TILES * TILES];
        let bounds = (DVec3::new(-0.2, -0.2, 4.), DVec3::new(0.2, 0.2, 5.));
        let class = |depth: Option<&[f32]>, matrix| {
            View {
                camera: &c,
                size: [800, 600],
                depth,
            }
            .classify(bounds, matrix)
        };
        let here = DMat4::IDENTITY;
        assert_eq!(class(Some(&depths), here), Class::Occluded);
        depths[TILES * TILES / 2 + TILES / 2] = 1.;
        assert_eq!(
            class(Some(&depths), here),
            Class::Visible,
            "a hole in the fairing reveals the part"
        );
        let outside = class(None, DMat4::from_translation(DVec3::X * 3.));
        assert_eq!(outside, Class::Outside);
        for z in [-20., 20.] {
            assert_eq!(
                class(None, DMat4::from_translation(DVec3::Z * z)),
                Class::Outside
            );
        }
        assert_eq!(
            class(None, DMat4::from_scale(DVec3::splat(0.001))),
            Class::Tiny
        );
        assert_eq!(outside.max(class(None, here)), Class::Visible);
    }

    #[test]
    fn orbit_requires_consistent_observations() {
        let mut v = Visibility::default();
        for _ in 0..STABLE {
            v.observe(1, Class::Outside);
        }
        for class in [
            Class::Visible,
            Class::Outside,
            Class::Visible,
            Class::Visible,
        ] {
            v.observe(1, class);
            assert_eq!(v.class(1), Class::Outside);
        }
        v.observe(1, Class::Visible);
        assert_eq!(v.class(1), Class::Visible);
    }
}
