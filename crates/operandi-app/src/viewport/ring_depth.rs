//! Rotate rings drawn with depth (GitHub #392, approved by the maintainer
//! 2026-12-02; UIC-321): the part of a ring nearer the camera than
//! the handle's centre is thicker and brighter, the part behind it thinner
//! and fainter, so the ring's tilt reads in a perspective view. While a
//! ring is dragged, a short thick piece of it turns with the rotation and
//! shows how far it has gone.
use super::*;
use crate::viewport::handles::RingFrame;

/// A ring's line width where it is nearest the camera, as a multiple of
/// the handle line width (Preferences > Handles).
pub(crate) const RING_FRONT_WIDTH: f32 = 2.;
/// ... and where it is farthest.
pub(crate) const RING_BACK_WIDTH: f32 = 0.6;
/// The farthest part's opacity (1 is the nearest part's).
pub(crate) const RING_BACK_ALPHA: f32 = 0.3;
/// The dragged ring's angle marker: its length along the ring.
pub(crate) const MARKER_DEGREES: f64 = 5.;
/// ... its line width, as a multiple of the handle line width.
pub(crate) const MARKER_WIDTH: f32 = 4.;
/// Points along the marker, enough for a smooth arc.
const MARKER_POINTS: usize = 6;

/// How near the camera a point of a ring is: 1 at the near side, 0.5 level
/// with the centre, 0 at the far side. `depth` and `center_depth` are view
/// depths; `radius` the ring's world radius.
pub(crate) fn nearness(depth: f64, center_depth: f64, radius: f64) -> f32 {
    if radius <= 0. {
        return 0.5;
    }
    (0.5 + (center_depth - depth) / (2. * radius)).clamp(0., 1.) as f32
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Operandi {
    /// Ring `axis`'s drawn pieces: each segment's two ends and how near the
    /// camera it is (`nearness`).
    pub(crate) fn ring_pieces(&self, axis: usize, r: Rect) -> Vec<([Pos2; 2], f32)> {
        let Some(ring) = self.ring_frame(axis, r) else {
            return Vec::new();
        };
        let Some((_, center_depth)) = self.camera.project(ring.center, r) else {
            return Vec::new();
        };
        let points: Vec<Option<(Pos2, f64)>> = (0..RingFrame::points())
            .map(|i| self.camera.project(ring.point(RingFrame::angle_of(i)), r))
            .collect();
        points
            .windows(2)
            .filter_map(|w| {
                let ((a, da), (b, db)) = (w[0]?, w[1]?);
                let near = nearness((da + db) / 2., center_depth, ring.radius);
                Some(([a, b], near))
            })
            .collect()
    }

    /// Draw ring `axis` with depth: wide and opaque in front, thin and faint
    /// behind (#392). The marker goes on when the ring is being dragged.
    pub(crate) fn draw_rotation_ring(
        &self,
        painter: &Painter,
        axis: usize,
        r: Rect,
        color: Color32,
    ) {
        let width = self.handle_preferences.line_width;
        for ([a, b], near) in self.ring_pieces(axis, r) {
            let stroke = Stroke::new(
                width * mix(RING_BACK_WIDTH, RING_FRONT_WIDTH, near),
                color.gamma_multiply(mix(RING_BACK_ALPHA, 1., near)),
            );
            painter.line_segment([a, b], stroke);
        }
        if self.dragged_ring() == Some(axis) {
            let marker = self.ring_marker(axis, r);
            if marker.len() > 1 {
                painter.add(Shape::line(
                    marker,
                    Stroke::new(width * MARKER_WIDTH, color),
                ));
            }
        }
    }

    /// The ring being dragged (0, 1, 2 for X, Y, Z), if any.
    pub(crate) fn dragged_ring(&self) -> Option<usize> {
        match self.navigation.as_ref().map(|g| &g.kind) {
            Some(input::GestureKind::Handle(axis, _, Tool::Rotate)) if *axis < 3 => Some(*axis),
            Some(input::GestureKind::Handle(axis, _, Tool::Transform)) if (3..6).contains(axis) => {
                Some(axis - 3)
            }
            _ => None,
        }
    }

    /// The angle marker on ring `axis`: `MARKER_DEGREES` of the ring from
    /// its start, which turns with the drag (#156), so it travels round as
    /// the selection turns.
    pub(crate) fn ring_marker(&self, axis: usize, r: Rect) -> Vec<Pos2> {
        let Some(ring) = self.ring_frame(axis, r) else {
            return Vec::new();
        };
        let span = MARKER_DEGREES.to_radians();
        (0..=MARKER_POINTS)
            .filter_map(|i| {
                let angle = span * i as f64 / MARKER_POINTS as f64;
                self.camera.project(ring.point(angle), r).map(|p| p.0)
            })
            .collect()
    }
}
