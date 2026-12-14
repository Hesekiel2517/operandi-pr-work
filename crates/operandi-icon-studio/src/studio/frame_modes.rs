//! The mode bar's Center and Pivot selection-mode icons (the nested
//! Center / Pivot button beside Materials). Both show the same clay cube
//! with its frame drawn apart from it, as the viewport draws it in those
//! modes: Center a ring round a dot at the item's origin, Pivot a diamond
//! with a line back to the origin.
use super::*;

/// The item: a clay cube up and to the right of the picture's middle.
const CUBE_AT: (f64, f64) = (0.17, 0.05);
/// The item cube's edge length.
const CUBE_SIZE: f64 = 0.5;
/// Where the origin sits in the picture: lower left, clear of the cube.
const ORIGIN_AT: (f64, f64) = (-0.3, -0.3);
/// Where the pivot sits in the picture: upper left, above the origin.
const PIVOT_AT: (f64, f64) = (-0.3, 0.3);
/// How far the markers are pulled toward the camera, so the cube never
/// hides them (along the view, so they keep their place in the picture).
const TOWARD_CAMERA: f64 = 0.35;
/// The Center ring's radius and wire thickness.
const RING_RADIUS: f64 = 0.19;
const RING_WIRE: f64 = 0.045;
/// Segments round the Center ring.
const RING_STEPS: u32 = 40;
/// The dot in the ring (Center) or at the origin end of the line (Pivot).
const DOT_RADIUS: f64 = 0.065;
/// The Pivot diamond's half-height.
const DIAMOND_RADIUS: f64 = 0.17;
/// The Pivot line's thickness.
const LINE_WIRE: f64 = 0.024;

/// The slug of a Center / Pivot mode sample, or `None` for any other.
pub(super) fn slug(sample: Sample) -> Option<&'static str> {
    Some(match sample {
        Sample::CenterMode => "center-mode",
        Sample::PivotMode => "pivot-mode",
        _ => return None,
    })
}

/// The mesh of a Center / Pivot mode sample, or `None` for any other.
pub(super) fn sample_mesh(sample: Sample) -> Result<Option<Mesh>> {
    Ok(Some(match sample {
        Sample::CenterMode => center_mode()?,
        Sample::PivotMode => pivot_mode()?,
        _ => return Ok(None),
    }))
}

/// A point at (x, y) in the picture, pulled toward the camera.
fn marker_at((x, y): (f64, f64)) -> DVec3 {
    flat(x, y) + DVec3::ONE.normalize() * TOWARD_CAMERA
}

fn item_cube() -> Result<Mesh> {
    cube_at(flat(CUBE_AT.0, CUBE_AT.1), CUBE_SIZE, CLAY)
}

/// Center: the cube, and a selected ring round a selected dot at its
/// origin, facing the viewer.
fn center_mode() -> Result<Mesh> {
    let origin = marker_at(ORIGIN_AT);
    let ring: Vec<DVec3> = (0..=RING_STEPS)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k) / f64::from(RING_STEPS);
            origin + flat(RING_RADIUS * a.cos(), RING_RADIUS * a.sin())
        })
        .collect();
    merge(vec![
        item_cube()?,
        tube(&ring, RING_WIRE, 10, "Selected")?,
        ball(origin, DOT_RADIUS, "Selected")?,
    ])
}

/// Pivot: the cube, a selected diamond at the pivot and an ink line down
/// to an ink dot at the origin.
fn pivot_mode() -> Result<Mesh> {
    let origin = marker_at(ORIGIN_AT);
    let pivot = marker_at(PIVOT_AT);
    merge(vec![
        item_cube()?,
        tube(&[origin, pivot], LINE_WIRE, 8, "Ink")?,
        ball(origin, DOT_RADIUS, "Ink")?,
        faceted_ball(pivot, DIAMOND_RADIUS, 4, 2, "Selected")?,
    ])
}
