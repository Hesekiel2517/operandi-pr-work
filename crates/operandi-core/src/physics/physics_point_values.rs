//! Simulated points shown by their values (physics plan section 13,
//! derived output): what the simulation values of particles and material
//! points change in what is shown, never in the simulation.
//!
//! * `scale` multiplies a point's size: the viewport's balls and a
//!   Replicator's copies grow and shrink with it (a spark that shrinks as
//!   it cools, a pebble picked bigger by a rule).
//! * `swollen`, which the solver writes for a material point that swells
//!   (`swell`), multiplies its size too: a Particle Surface's blob and a
//!   copy grow with the point, so a far-swollen body shows whole and not
//!   as layers of small blobs with gaps between them.
//! * `member` picks which of a Replicator's prototypes a point shows
//!   (rounded, held to the prototypes there are).
//! * Every value becomes a weight map of its own name on the shown
//!   points, for a Replicator's point source and for scripts.
//!
//! The solver never reads these names, so setting them changes nothing
//! that is simulated. Names are Operandi's own and *provisional*
//! (PHYS-Q46).
#[cfg(feature = "physics")]
use operandi_physics as op;

use crate::TypedMap;
use crate::physics_particles::PointData;

/// The value that multiplies a shown point's size.
pub const SCALE: &str = "scale";
/// The value that picks a shown point's prototype.
pub const MEMBER: &str = "member";

/// `values` (one per point of `data`) on `data`: sizes times `scale` and
/// `swollen`, prototypes from `member`, and every value kept by name.
#[cfg(feature = "physics")]
pub(crate) fn apply(data: &mut PointData, values: &op::values::Values) {
    let n = data.len();
    for name in [SCALE, op::values::SWOLLEN] {
        if let Some(scale) = values.get(name) {
            data.sizes.resize(n, 1.0);
            for (size, &s) in data.sizes.iter_mut().zip(scale) {
                *size *= shown_scale(s);
            }
        }
    }
    if let Some(member) = values.get(MEMBER) {
        data.members.resize(n, 0);
        for (m, &v) in data.members.iter_mut().zip(member) {
            *m = picked(v, data.prototypes);
        }
    }
    data.values = (values.channels.iter())
        .filter(|c| c.data.len() == n)
        .map(|c| (c.name.clone(), c.data.clone()))
        .collect();
    data.values.sort_by(|a, b| a.0.cmp(&b.0));
}

/// A `scale` value as a size factor: below 0 is 0 (the point shows
/// nothing), and a value that isn't a number leaves the size be.
#[cfg(feature = "physics")]
fn shown_scale(s: f32) -> f64 {
    if s.is_finite() {
        f64::from(s.max(0.0))
    } else {
        1.0
    }
}

/// A `member` value as a prototype: the nearest whole number, held to
/// `0..prototypes`.
#[cfg(feature = "physics")]
fn picked(v: f32, prototypes: u32) -> u32 {
    let last = prototypes.max(1) - 1;
    if !v.is_finite() {
        return 0;
    }
    (v.round().max(0.0) as u32).min(last)
}

/// One weight map per value of `data`, named after it.
pub(crate) fn value_maps(data: &PointData) -> impl Iterator<Item = (String, TypedMap)> + '_ {
    data.values.iter().map(|(name, v)| {
        let map = TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: false,
            points: (v.iter().enumerate())
                .map(|(i, &x)| (i as u32, vec![f64::from(x)]))
                .collect(),
            corners: Vec::new(),
        };
        (name.clone(), map)
    })
}

#[cfg(all(test, feature = "physics"))]
mod tests {
    use super::*;

    fn values(name: &str, data: Vec<f32>) -> op::values::Values {
        op::values::Values {
            channels: vec![op::values::Channel {
                name: name.into(),
                data,
            }],
        }
    }

    fn three(prototypes: u32) -> PointData {
        PointData {
            ids: vec![1, 2, 3],
            positions: vec![glam::DVec3::ZERO; 3],
            sizes: vec![1.0, 2.0, 1.0],
            members: vec![0; 3],
            prototypes,
            ..Default::default()
        }
    }

    #[test]
    fn scale_multiplies_the_size_and_a_bad_one_is_left_out() {
        let mut d = three(1);
        apply(&mut d, &values(SCALE, vec![0.5, 0.5, f32::NAN]));
        assert_eq!(d.sizes, vec![0.5, 1.0, 1.0]);
        let mut d = three(1);
        apply(&mut d, &values(SCALE, vec![-1.0, 3.0, 1.0]));
        assert_eq!(d.sizes, vec![0.0, 6.0, 1.0]);
    }

    #[test]
    fn a_swollen_point_shows_that_much_bigger_times_its_scale() {
        let mut d = three(1);
        apply(&mut d, &values(op::values::SWOLLEN, vec![3.0, 1.5, 1.0]));
        assert_eq!(d.sizes, vec![3.0, 3.0, 1.0]);
        let mut d = three(1);
        let mut both = values(SCALE, vec![0.5, 1.0, 2.0]);
        both.channels.push(op::values::Channel {
            name: op::values::SWOLLEN.into(),
            data: vec![2.0, 2.0, 2.0],
        });
        apply(&mut d, &both);
        assert_eq!(d.sizes, vec![1.0, 4.0, 4.0]);
    }

    #[test]
    fn member_picks_a_prototype_there_is() {
        let mut d = three(3);
        apply(&mut d, &values(MEMBER, vec![1.4, 7.0, -2.0]));
        assert_eq!(d.members, vec![1, 2, 0]);
        let mut d = three(1);
        apply(&mut d, &values(MEMBER, vec![1.0, 2.0, f32::INFINITY]));
        assert_eq!(d.members, vec![0, 0, 0]);
    }

    #[test]
    fn every_value_is_kept_by_name_and_becomes_a_map() {
        let mut d = three(1);
        let mut v = values("temp", vec![300.0, 900.0, 1200.0]);
        v.channels.push(op::values::Channel {
            name: "heat".into(),
            data: vec![1.0, 2.0, 3.0],
        });
        apply(&mut d, &v);
        let names: Vec<&str> = d.values.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["heat", "temp"]);
        let maps: Vec<(String, TypedMap)> = value_maps(&d).collect();
        assert_eq!(maps[1].0, "temp");
        assert_eq!(maps[1].1.points[&2], vec![1200.0]);
        assert_eq!(d.sizes, vec![1.0, 2.0, 1.0], "no scale: sizes as they were");
    }
}
