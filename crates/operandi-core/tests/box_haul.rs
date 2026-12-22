//! Box side hauling may cross the opposite side: the box is built on the
//! other side with outward-facing polygons.
use glam::DVec3;
use operandi_core::primitive::{BoxBounds, BoxHandleMode, segmented_cube};

#[test]
fn hauling_flat_box_downward_builds_an_outward_box_below() {
    // Flat box drawn on the ground (zero height), haul +Y below the plane.
    let flat = BoxBounds::new(DVec3::ZERO, DVec3::new(2., 0., 2.)).unwrap();
    let down = flat
        .haul_side(1, true, -1.5, BoxHandleMode::Resize)
        .unwrap();
    assert_eq!(down.min.y, -1.5);
    assert_eq!(down.max.y, 0.);
    let mesh = segmented_cube(down.position(), down.size(), [1; 3]).unwrap();
    mesh.validate().unwrap();
    // Every face points away from the box center.
    let center = down.position();
    for f in 0..mesh.faces.len() {
        assert!(mesh.normal(f).dot(mesh.center(f) - center) > 0.);
    }
}

#[test]
fn hauling_past_the_opposite_side_flips_and_from_center_stays_symmetric() {
    let b = BoxBounds::new(DVec3::ZERO, DVec3::splat(2.)).unwrap();
    let flipped = b.haul_side(2, true, -3., BoxHandleMode::Resize).unwrap();
    assert_eq!((flipped.min.z, flipped.max.z), (-3., -1.));
    let centered = b
        .haul_side(2, true, -3., BoxHandleMode::FromCenter)
        .unwrap();
    assert_eq!((centered.min.z, centered.max.z), (-3., 3.));
}

/// #1451: a Ctrl drag grows every axis by the same amount from the centre
/// and stops when the thinnest axis is flat.
#[test]
fn hauling_evenly_grows_every_axis_from_the_centre() {
    let b = BoxBounds::new(DVec3::new(1., 2., 3.), DVec3::new(2., 1., 4.)).unwrap();
    for (axis, coordinate) in [(0, 2.25), (0, -0.25), (1, 2.75), (2, 0.75)] {
        let grown = b.haul_evenly(axis, coordinate).unwrap();
        assert!(grown.position().abs_diff_eq(b.position(), 1e-12));
        assert!(grown.size().abs_diff_eq(b.size() + 0.5, 1e-12), "{axis}");
    }
    let thin = b.haul_evenly(0, 1.).unwrap();
    assert!(thin.size().abs_diff_eq(DVec3::new(1., 0., 3.), 1e-12));
    assert!(b.haul_evenly(3, 1.).is_err() && b.haul_evenly(0, f64::NAN).is_err());
}
