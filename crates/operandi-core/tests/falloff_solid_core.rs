//! Solid Core on Radial and Cylinder falloffs (GitHub #214): full weight
//! out to a share of the radius, then the shape eases over the rest.
use glam::DVec3;
use operandi_core::*;

fn radial(core: f64) -> RadialFalloff {
    RadialFalloff {
        size: DVec3::splat(2.),
        solid_core: core,
        ..Default::default()
    }
}

#[test]
fn no_core_is_the_plain_shape() {
    let plain = radial(0.);
    for d in [0., 0.5, 1.2, 1.9] {
        let w = plain.weight(DVec3::new(d, 0., 0.));
        assert!(
            (w - FalloffShape::Linear.weight(d / 2.)).abs() < 1e-12,
            "{d}"
        );
    }
    assert_eq!(plain.weight(DVec3::new(2.5, 0., 0.)), 0.);
}

#[test]
fn radial_core_holds_full_weight_then_eases_over_the_rest() {
    // Size 2, core 50%: full out to 1 m, then Linear from 1 m to 2 m.
    let f = radial(0.5);
    let w = |x: f64| f.weight(DVec3::new(x, 0., 0.));
    assert_eq!(w(0.), 1.);
    assert_eq!(w(0.6), 1.);
    assert_eq!(w(1.), 1.);
    assert!((w(1.5) - 0.5).abs() < 1e-12, "{}", w(1.5));
    assert_eq!(w(2.), 0.);
    assert_eq!(w(3.), 0.);
    // The shape still applies to the eased part.
    let smooth = RadialFalloff {
        shape: FalloffShape::Smooth,
        ..f
    };
    let s = smooth.weight(DVec3::new(1.5, 0., 0.));
    assert!((s - FalloffShape::Smooth.weight(0.5)).abs() < 1e-12);
}

#[test]
fn a_full_core_is_a_hard_edge() {
    let f = radial(1.);
    assert_eq!(f.weight(DVec3::new(1.99, 0., 0.)), 1.);
    assert_eq!(f.weight(DVec3::new(2., 0., 0.)), 0.);
}

#[test]
fn cylinder_core_ignores_the_axis() {
    let f = CylinderFalloff {
        size: DVec3::splat(2.),
        axis: 1,
        solid_core: 0.5,
        ..Default::default()
    };
    // Far along the axis, still inside the core across it.
    assert_eq!(f.weight(DVec3::new(0.8, 50., 0.)), 1.);
    assert!((f.weight(DVec3::new(0., -9., 1.5)) - 0.5).abs() < 1e-12);
    assert_eq!(f.weight(DVec3::new(2.5, 0., 0.)), 0.);
}

#[test]
fn a_core_outside_0_to_100_percent_is_refused() {
    for bad in [-0.1, 1.5, f64::NAN] {
        assert!(Falloff::Radial(radial(bad)).validate().is_err(), "{bad}");
        let c = CylinderFalloff {
            solid_core: bad,
            ..Default::default()
        };
        assert!(Falloff::Cylinder(c).validate().is_err(), "{bad}");
    }
    assert!(Falloff::Radial(radial(0.25)).validate().is_ok());
}

#[test]
fn saved_files_without_a_core_read_as_none_and_none_is_not_written() {
    let plain = serde_json::to_string(&Falloff::Radial(radial(0.))).unwrap();
    assert!(!plain.contains("solid_core"), "{plain}");
    let back: Falloff = serde_json::from_str(&plain).unwrap();
    assert_eq!(back, Falloff::Radial(radial(0.)));
    let cored = Falloff::Cylinder(CylinderFalloff {
        solid_core: 0.25,
        ..Default::default()
    });
    let text = serde_json::to_string(&cored).unwrap();
    assert_eq!(serde_json::from_str::<Falloff>(&text).unwrap(), cored);
}
