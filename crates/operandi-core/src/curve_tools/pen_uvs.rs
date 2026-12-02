//! Pen Make UVs layouts (spec pen-curves-2026-12-02, PC-13).
//!
//! - Planar (Project To Backdrop with no picture, or Action Axis): u = x / s,
//!   v = y / s, s the larger of the drawn line's width and height, with no
//!   offset. A wall is scaled by its centre line, not its own outline.
//! - U/V Direction on a wall: u is how far along the drawn line the wall
//!   point's path point sits (arc length, 0 to 1), v runs from 0 on the
//!   wall's right side to 1 / (segments of the line) on its left, whatever
//!   the Offset (provisional: measured on one 3-segment line).
use glam::{DVec2, DVec3};

/// Below this extent (metres) the drawn line counts as a point: planar UVs
/// use a scale of 1 instead of dividing by nearly nothing.
const MIN_EXTENT: f64 = 1e-12;

/// Planar Texture UVs for `points` (the new geometry), scaled by the
/// drawn line `path`'s larger extent in X and Y.
pub(crate) fn planar_uvs(path: &[DVec3], points: &[DVec3]) -> Vec<DVec2> {
    let (lo, hi) = path.iter().fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p.truncate()), hi.max(p.truncate())),
    );
    let extent = (hi - lo).max_element();
    let scale = if extent.is_finite() && extent > MIN_EXTENT {
        extent
    } else {
        1.
    };
    points.iter().map(|p| p.truncate() / scale).collect()
}

/// U/V Direction Texture UVs for a wall built along `path` (closed when
/// `close` and three or more points), one per wall point from its
/// `sources` (path point, left side).
pub(crate) fn along_wall_uvs(path: &[DVec3], close: bool, sources: &[(usize, bool)]) -> Vec<DVec2> {
    let n = path.len();
    let closed = close && n >= 3;
    let segments = if closed { n } else { n.saturating_sub(1) };
    // Arc length at each path point; a closed wall's total includes the
    // closing segment.
    let mut along = vec![0.; n];
    for i in 1..n {
        along[i] = along[i - 1] + path[i].distance(path[i - 1]);
    }
    let total = along.last().copied().unwrap_or(0.)
        + if closed {
            path[n - 1].distance(path[0])
        } else {
            0.
        };
    let across = 1. / segments.max(1) as f64;
    sources
        .iter()
        .map(|&(i, left)| {
            let u = if total > MIN_EXTENT {
                along[i] / total
            } else {
                0.
            };
            DVec2::new(u, if left { across } else { 0. })
        })
        .collect()
}
