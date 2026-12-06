//! Cone Bulge (leftovers-parity-2026-12-03 LO-01): each ring becomes a
//! superellipse with exponent n = 2 + Bulge, scaled to that ring's radius,
//! as the Cylinder's. Measured on a 16-sided, 2-segment cone of radius 0.5
//! and height 1.5.
use glam::{DVec2, DVec3};
use operandi_core::*;

const MEASURED: f64 = 5e-5;

fn cone(bulge: f64) -> Mesh {
    cone_geometry(&ConeParameters {
        size: DVec3::new(0.5, 0.75, 0.5),
        sides: 16,
        segments: 2,
        bulge,
        ..Default::default()
    })
    .unwrap()
}
/// Ring `ring`'s point `i` in the plane across the Y axis.
fn across(m: &Mesh, ring: usize, i: usize) -> DVec2 {
    let v = m.vertices[ring * 16 + i];
    DVec2::new(v.x, v.z)
}

#[test]
fn rings_follow_the_measured_superellipse() {
    // (Bulge, base ring at 45°, middle ring at 45°).
    for (bulge, base, middle) in [
        (0.5, 0.53589, 0.26794),
        (1., 0.56123, 0.28062),
        (-0.5, 0.44545, 0.22272),
    ] {
        let m = cone(bulge);
        let got = across(&m, 0, 2).length();
        assert!((got - base).abs() < MEASURED, "Bulge {bulge}: {got}");
        let got = across(&m, 1, 2).length();
        assert!(
            (got - middle).abs() < MEASURED,
            "Bulge {bulge} middle: {got}"
        );
        // The apex doesn't move.
        assert_eq!(m.vertices[32], cone(0.).vertices[32]);
    }
    // Bulge 0.5: the 22.5° point goes to 0.52347 at 26.29°.
    let p = across(&cone(0.5), 0, 1).abs();
    let (along, other) = (p.max_element(), p.min_element());
    assert!((p.length() - 0.52347).abs() < MEASURED, "{}", p.length());
    let degrees = other.atan2(along).to_degrees();
    assert!((degrees - 26.29).abs() < 0.005, "{degrees}");
}

#[test]
fn bulge_zero_is_the_round_cone_and_points_on_the_axes_stay() {
    let round = cone(0.);
    assert_eq!(
        round,
        cone_geometry(&ConeParameters {
            size: DVec3::new(0.5, 0.75, 0.5),
            sides: 16,
            segments: 2,
            ..Default::default()
        })
        .unwrap()
    );
    let bulged = cone(0.8);
    for i in [0, 4, 8, 12] {
        assert!(across(&bulged, 0, i).distance(across(&round, 0, i)) < 1e-12);
    }
}

#[test]
fn bulge_below_the_floor_is_refused() {
    let p = ConeParameters {
        bulge: -1.6,
        ..Default::default()
    };
    assert!(cone_geometry(&p).is_err());
    let p = ConeParameters {
        bulge: f64::NAN,
        ..Default::default()
    };
    assert!(cone_geometry(&p).is_err());
}

#[test]
fn quad_grid_and_radial_caps_follow_the_bulged_ring() {
    for cap in [ConeCap::QuadGrid, ConeCap::Radial, ConeCap::Single] {
        for bulge in [-1.2, 1.5] {
            let m = cone_geometry(&ConeParameters {
                sides: 12,
                bottom_cap: cap,
                bulge,
                ..Default::default()
            })
            .unwrap();
            m.validate().unwrap();
        }
    }
}
