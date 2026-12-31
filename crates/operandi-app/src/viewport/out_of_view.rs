//! Big meshes no part of which is in a view aren't drawn in it. The
//! graphics card runs every corner of a drawn mesh through its vertex
//! stage whether or not it lands on screen: with nine items showing a
//! 486k-quad model and one of them in view, that was 21 of a frame's
//! 24 ms (2026-12-02).
use super::*;

/// How far past an edge of the view (as a share of the view's half width
/// or height) a mesh's box may reach and still count as in view: its wire
/// is a few points wide, and the card places it in single precision.
const EDGE_MARGIN: f64 = 0.05;
/// The share of the near distance a box must stay under to count as
/// wholly nearer than the near plane.
const NEAR_MARGIN: f64 = 0.5;

/// Whether the box `lo`..`hi` placed by `matrix` lies wholly outside what
/// `camera` shows (gpu_scene.rs `camera_uniform`, projected as the shader
/// does): every corner beyond the same side of the view, or, in
/// perspective, nearer than the near plane.
pub(super) fn out_of_view(camera: &[f32; 24], lo: DVec3, hi: DVec3, matrix: glam::DMat4) -> bool {
    let v = |i: usize| DVec3::new(camera[i].into(), camera[i + 1].into(), camera[i + 2].into());
    let (eye, right, up, forward) = (v(0), v(4), v(8), v(12));
    let (sx, sy) = (f64::from(camera[16]), f64::from(camera[17]));
    let perspective = camera[18] > 0.5;
    let near = f64::from(camera[19]);
    // Per side (right, left, top, bottom, near): every corner so far is
    // beyond it.
    let mut beyond = [true; 5];
    for i in 0..8 {
        let corner = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let p = matrix.transform_point3(corner) - eye;
        if !p.is_finite() {
            return false;
        }
        let z = p.dot(forward);
        // Clip space: x and y within ±w, w the depth in perspective.
        // [7] and [11]: how far the picture is slid on screen.
        let w = if perspective { z } else { 1. };
        let x = p.dot(right) * sx + f64::from(camera[7]) * w;
        let y = p.dot(up) * sy + f64::from(camera[11]) * w;
        let w = w * (1. + EDGE_MARGIN);
        let sides = [
            x > w,
            -x > w,
            y > w,
            -y > w,
            perspective && z < near * NEAR_MARGIN,
        ];
        for (all, this) in beyond.iter_mut().zip(sides) {
            *all &= this;
        }
    }
    beyond.contains(&true)
}

/// Under this many points across on screen, an unselected item is left
/// undrawn (`too_small`). One point is two pixels on a Retina screen: a
/// full-bike view has hundreds of bolts this size, each still costing
/// its whole fill and wire in the card's vertex stage (O9, 2026-12-04).
/// Kept low so nothing visibly pops in or out while orbiting.
pub(super) const TINY_POINTS: f64 = 1.;

/// Whether the box `lo`..`hi` placed by `matrix` covers less than
/// `TINY_POINTS` across in both directions in the view `camera` shows
/// (gpu_scene.rs `camera_uniform`; its `[20]`, `[21]` are the view's
/// size in points). A box reaching nearer than the near plane is never
/// tiny.
pub(super) fn too_small(camera: &[f32; 24], lo: DVec3, hi: DVec3, matrix: glam::DMat4) -> bool {
    let v = |i: usize| DVec3::new(camera[i].into(), camera[i + 1].into(), camera[i + 2].into());
    let (eye, right, up, forward) = (v(0), v(4), v(8), v(12));
    let (sx, sy) = (f64::from(camera[16]), f64::from(camera[17]));
    let perspective = camera[18] > 0.5;
    let near = f64::from(camera[19]);
    // Half the view's size in points: clip space's ±1 spans it.
    let (half_w, half_h) = (f64::from(camera[20]) * 0.5, f64::from(camera[21]) * 0.5);
    let (mut x_lo, mut x_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y_lo, mut y_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..8 {
        let corner = DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        );
        let p = matrix.transform_point3(corner) - eye;
        let z = p.dot(forward);
        if !p.is_finite() || (perspective && z < near) {
            return false;
        }
        let w = if perspective { z } else { 1. };
        let (x, y) = (p.dot(right) * sx / w * half_w, p.dot(up) * sy / w * half_h);
        (x_lo, x_hi) = (x_lo.min(x), x_hi.max(x));
        (y_lo, y_hi) = (y_lo.min(y), y_hi.max(y));
    }
    x_hi - x_lo < TINY_POINTS && y_hi - y_lo < TINY_POINTS
}

#[cfg(test)]
thread_local! {
    /// Items left undrawn for being out of view, on this thread (tests).
    static LEFT_OUT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Items left undrawn for being too small (O9), on this thread
    /// (tests). Kept apart from `LEFT_OUT`: an item can be both, and a
    /// test of one must not count the other.
    static TINY_LEFT_OUT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
/// Counts an item left undrawn for being out of view (tests read it).
pub(super) fn count_left_out() {
    #[cfg(test)]
    LEFT_OUT.with(|n| n.set(n.get() + 1));
}
/// How many times this thread's frames left an item undrawn for being
/// out of view.
#[cfg(test)]
pub(crate) fn left_out() -> u64 {
    LEFT_OUT.with(std::cell::Cell::get)
}
/// Counts an item left undrawn for being too small (tests read it).
pub(super) fn count_tiny_left_out() {
    #[cfg(test)]
    TINY_LEFT_OUT.with(|n| n.set(n.get() + 1));
}
/// How many times this thread's frames left an item undrawn for being
/// too small (`too_small`).
#[cfg(test)]
pub(crate) fn tiny_left_out() -> u64 {
    TINY_LEFT_OUT.with(std::cell::Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box counted as out of view has no point that projects into the
    /// view, in perspective and orthographic views, boxes all round the
    /// camera and behind it; and boxes at the orbit centre are in view.
    #[test]
    fn boxes_out_of_view_have_no_point_on_screen() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(900., 600.));
        let mut culled = 0;
        for view in [View::Perspective, View::Front, View::Top] {
            let mut camera = Camera {
                view,
                ..Default::default()
            };
            camera.yaw += 0.4;
            camera.pitch -= 0.3;
            let uniform = crate::gpu_scene::camera_uniform(&camera, r, false);
            let turn = glam::DMat4::from_scale_rotation_translation(
                DVec3::new(1.5, 0.5, 2.),
                glam::DQuat::from_rotation_y(0.7),
                DVec3::ZERO,
            );
            for k in 0..400 {
                // Centres on a growing spiral round the orbit centre.
                let (a, b) = (f64::from(k) * 0.61, f64::from(k) * 0.37);
                let reach = 0.05 * f64::from(k);
                let centre = DVec3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos()) * reach;
                let matrix = glam::DMat4::from_translation(centre) * turn;
                let (lo, hi) = (DVec3::splat(-0.5), DVec3::splat(0.5));
                let out = out_of_view(&uniform, lo, hi, matrix);
                if k == 0 {
                    assert!(!out, "a box at the orbit centre is in view");
                }
                if !out {
                    continue;
                }
                culled += 1;
                for s in 0..125 {
                    let at =
                        DVec3::new(f64::from(s % 5), f64::from(s / 5 % 5), f64::from(s / 25)) / 4.;
                    let p = matrix.transform_point3(lo + (hi - lo) * at);
                    let on_screen = camera.project(p, r).is_some_and(|(q, _)| r.contains(q));
                    assert!(!on_screen, "{view:?} box {k}: {p} is on screen");
                }
            }
        }
        assert!(
            culled > 300,
            "boxes off to the sides are out of view: {culled}"
        );
    }

    /// A box counts as tiny exactly when what it covers on screen
    /// (projected point by point, as `Camera::project` does) is under
    /// `TINY_POINTS` across, in perspective and orthographic views, and
    /// a box round the eye never does.
    #[test]
    fn tiny_boxes_cover_under_a_point() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(900., 600.));
        for view in [View::Perspective, View::Front, View::Top] {
            let mut camera = Camera {
                view,
                ..Default::default()
            };
            camera.yaw += 0.4;
            camera.pitch -= 0.3;
            let uniform = crate::gpu_scene::camera_uniform(&camera, r, false);
            let (mut tiny, mut big) = (0, 0);
            for k in 0..60 {
                // Boxes shrinking from a tenth of a unit to a ten-thousandth.
                let size = 0.1 * 0.85f64.powi(k);
                let matrix = glam::DMat4::from_translation(DVec3::new(0.3, -0.2, 0.1));
                let (lo, hi) = (DVec3::splat(-size), DVec3::splat(size));
                let (mut a, mut b) = (Pos2::new(f32::MAX, f32::MAX), Pos2::new(f32::MIN, f32::MIN));
                for s in 0..8 {
                    let at = DVec3::new(f64::from(s & 1), f64::from(s >> 1 & 1), f64::from(s >> 2));
                    let (q, _) = camera
                        .project(matrix.transform_point3(lo + (hi - lo) * at), r)
                        .expect("in front of the camera");
                    (a, b) = (a.min(q), b.max(q));
                }
                let across = f64::from((b.x - a.x).max(b.y - a.y));
                let small = too_small(&uniform, lo, hi, matrix);
                // A little slack for single-precision rounding.
                if across < TINY_POINTS * 0.99 {
                    assert!(small, "{view:?} box {k} is {across} points across");
                } else if across > TINY_POINTS * 1.01 {
                    assert!(!small, "{view:?} box {k} is {across} points across");
                }
                if small { tiny += 1 } else { big += 1 }
            }
            assert!(tiny > 5 && big > 5, "{view:?}: {tiny} tiny, {big} not");
            // A small box round the eye reaches past the near plane.
            if view == View::Perspective {
                let eye = camera.basis().0;
                let matrix = glam::DMat4::from_translation(eye);
                assert!(!too_small(
                    &uniform,
                    DVec3::splat(-1e-6),
                    DVec3::splat(1e-6),
                    matrix
                ));
            }
        }
    }
}
