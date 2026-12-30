//! Bend++ in the view: the box it is fitted to and its handles
//! (`operandi_core::deformers::{deform_box, bend_box}`). The first half
//! (outline, square ends) only knows about the box, for other box-driven
//! deform tools later; the second half is Bend++'s own.
//!
//! - The box: thin where it started, and drawn bent as the mesh bends.
//! - A square on each end: drag along the box to set where the effect
//!   starts and stops.
//! - A ball past the moving end: drag it the way it leans for Strength.
//! - A ring round the end that stays, with an arrow: drag it for Direction.
//! - Off the handles, a left or right drag sets Strength (UIC-76), at the
//!   rate Bend's own ring takes. A click without a drag changes nothing
//!   (UIC-77).
use super::*;
use operandi_core::BendBoxOptions;
use operandi_core::deformers::deform_box::DeformBox;

/// The Direction ring's radius on screen at Handle Scale 1: Bend's.
const RING_PIXELS: f64 = 72.;
/// Points per ring.
const RING_SEGMENTS: usize = 64;
/// How near (points) a press must land to grab the ring's line.
const RING_GRAB: f32 = 6.;
/// How far past the box's end the Strength ball sits, on screen.
const BALL_OFFSET_PIXELS: f64 = 34.;
const BALL_RADIUS: f32 = 6.;
/// Half the side of a square end.
const END_HALF: f32 = 5.;
/// Pieces the bent outline's long edges are drawn in.
const OUTLINE_SEGMENTS: usize = 24;
/// The straight box's opacity beside the bent one.
const START_BOX_OPACITY: f32 = 0.35;
/// Strength per point of a sideways drag: 100 points turn 1 radian.
const RADIANS_PER_POINT: f64 = 0.01;
/// A handle whose direction runs so nearly at the camera that a metre of it
/// shows shorter than this share of a metre across the view can't be dragged
/// along it.
const EDGE_ON: f64 = 0.15;

/// The part of the handles a press or the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BoxPart {
    Strength,
    Direction,
    Bottom,
    Top,
    /// Off the handles: a sideways drag sets Strength.
    Off,
}

/// What a Bend++ press drags, from the parameters at the press.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoxDrag {
    pub base: Parameters,
    pub part: BoxPart,
}

/// The corners' shares of the box's two short sides, round the box.
const CORNERS: [(f64, f64); 4] = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)];

/// The box's outline as world polylines, each point moved by `place`.
fn outline(area: &DeformBox, place: impl Fn(DVec3) -> DVec3) -> Vec<Vec<DVec3>> {
    let mut lines = Vec::with_capacity(CORNERS.len() + 2);
    for (side, other) in CORNERS {
        lines.push(
            (0..=OUTLINE_SEGMENTS)
                .map(|i| {
                    let along = 2. * i as f64 / OUTLINE_SEGMENTS as f64 - 1.;
                    place(area.at(along, side, other))
                })
                .collect(),
        );
    }
    for along in [-1., 1.] {
        lines.push(
            (0..=CORNERS.len())
                .map(|i| {
                    let (side, other) = CORNERS[i % CORNERS.len()];
                    place(area.at(along, side, other))
                })
                .collect(),
        );
    }
    lines
}

/// Where along the line `at + direction * t` the view ray comes nearest;
/// `None` when it looks down the line.
fn nearest_on_line(at: DVec3, direction: DVec3, ray: (DVec3, DVec3)) -> Option<f64> {
    let (origin, toward) = ray;
    let cos = direction.dot(toward);
    let across = 1. - cos * cos;
    if across < EDGE_ON * EDGE_ON {
        return None;
    }
    let from = at - origin;
    Some((cos * toward.dot(from) - direction.dot(from)) / across)
}

impl Operandi {
    /// Metres a screen point covers at `at`.
    fn metres_per_point_at(&self, at: DVec3, r: Rect) -> Option<f64> {
        let (_, depth) = self.camera.project(at, r)?;
        let distance = if self.camera.view == View::Perspective {
            depth
        } else {
            self.camera.distance
        };
        Some(distance / (r.height() as f64 * 0.9))
    }

    /// How far the pointer went along `direction` at `at`, in metres.
    fn travel_along(
        &self,
        at: DVec3,
        direction: DVec3,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) -> Option<f64> {
        let nearest = |p| {
            let (origin, toward) = self.camera.ray(p, r);
            nearest_on_line(at, direction, (origin, toward.normalize_or_zero()))
        };
        Some(nearest(pos)? - nearest(start)?)
    }

    fn draw_world_line(&self, painter: &Painter, r: Rect, line: &[DVec3], stroke: Stroke) {
        for pair in line.windows(2) {
            if let (Some(a), Some(b)) = (
                self.camera.project(pair[0], r),
                self.camera.project(pair[1], r),
            ) {
                painter.line_segment([a.0, b.0], stroke);
            }
        }
    }

    // ------------------------------------------------------------ Bend++

    pub(crate) fn bend_box_params(&self) -> Option<Parameters> {
        self.editor
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::BendBox && !self.editor.is_armed())
            .map(|l| l.params.clone())
    }

    /// The Direction ring as a screen polyline, closed.
    pub(crate) fn bend_box_ring(&self, o: &BendBoxOptions, r: Rect) -> Vec<Pos2> {
        let Some(radius) = self.bend_box_ring_radius(o, r) else {
            return Vec::new();
        };
        (0..=RING_SEGMENTS)
            .filter_map(|i| {
                let degrees = i as f64 * 360. / RING_SEGMENTS as f64;
                let at = o.start() + o.area.direction(degrees) * radius;
                self.camera.project(at, r).map(|p| p.0)
            })
            .collect()
    }

    fn bend_box_ring_radius(&self, o: &BendBoxOptions, r: Rect) -> Option<f64> {
        let at = o.start();
        Some(self.metres_per_point_at(at, r)? * RING_PIXELS * self.handle_scale_at(at) as f64)
    }

    /// The Strength ball's place in the scene: past the moving end, bent
    /// along with it.
    pub(crate) fn bend_box_ball(&self, o: &BendBoxOptions, r: Rect) -> Option<DVec3> {
        let top = o.moving_end_is_top();
        let end = o.area.end(top);
        let past = self.metres_per_point_at(end, r)?
            * BALL_OFFSET_PIXELS
            * self.handle_scale_at(end) as f64;
        let away = o.area.along() * if top { past } else { -past };
        Some(o.place_on_box(end + away))
    }

    /// Which handle is under `pos`; `None` off them all.
    pub(crate) fn bend_box_hit(&self, pos: Pos2, r: Rect) -> Option<BoxPart> {
        let o = self.bend_box_params()?.bend_box;
        let grab = (self.handle_preferences.point_hit_size / 2.).max(BALL_RADIUS + 2.);
        let on = |at: DVec3| {
            self.camera
                .project(at, r)
                .is_some_and(|(p, _)| p.distance(pos) <= grab)
        };
        if self.bend_box_ball(&o, r).is_some_and(on) {
            return Some(BoxPart::Strength);
        }
        for (part, top) in [(BoxPart::Top, true), (BoxPart::Bottom, false)] {
            if on(o.area.end(top)) {
                return Some(part);
            }
        }
        self.bend_box_ring(&o, r)
            .windows(2)
            .any(|s| input::segment_distance(pos, s[0], s[1]) <= RING_GRAB)
            .then_some(BoxPart::Direction)
    }

    /// UIC-05: what dragging the handle under the pointer does.
    pub(crate) fn bend_box_tooltip(&self, pos: Pos2, r: Rect) -> Option<&'static str> {
        Some(match self.bend_box_hit(pos, r)? {
            BoxPart::Strength => {
                "Strength: drag to bend. Ctrl-drag: turn in steps of Rotation Snap Angle."
            }
            BoxPart::Direction => {
                "Direction: drag round to turn the way it bends. Ctrl-drag: turn in steps of Rotation Snap Angle."
            }
            BoxPart::Bottom | BoxPart::Top => {
                "Box end: drag along the box to set where the bend starts or stops."
            }
            BoxPart::Off => return None,
        })
    }

    /// A plain or Ctrl press with Bend++ live. Nothing changes until it
    /// moves.
    pub(crate) fn begin_bend_box(&mut self, pos: Pos2, r: Rect) -> input::GestureKind {
        let Some(base) = self.bend_box_params() else {
            return input::GestureKind::Blocked;
        };
        self.clear_fields();
        let part = self.bend_box_hit(pos, r).unwrap_or(BoxPart::Off);
        input::GestureKind::DeformBox(BoxDrag { base, part })
    }

    pub(crate) fn bend_box_drag(
        &mut self,
        drag: &BoxDrag,
        start: Pos2,
        pos: Pos2,
        r: Rect,
        ctrl: bool,
    ) {
        let mut params = drag.base.clone();
        let o = &mut params.bend_box;
        match drag.part {
            BoxPart::Strength => {
                o.strength += self.ball_degrees(&drag.base.bend_box, start, pos, r)
            }
            BoxPart::Off => o.strength += sideways_degrees(start, pos),
            BoxPart::Direction => {
                o.direction += self.ring_degrees(&drag.base.bend_box, start, pos, r)
            }
            BoxPart::Bottom | BoxPart::Top => {
                let top = drag.part == BoxPart::Top;
                let Some(by) = self.travel_along(o.area.end(top), o.area.along(), start, pos, r)
                else {
                    self.status =
                        "The box points at you here; orbit a little to drag its ends".into();
                    return;
                };
                o.area = o.area.with_end_moved(top, by);
            }
        }
        if ctrl {
            let turned = match drag.part {
                BoxPart::Strength | BoxPart::Off => Some(&mut o.strength),
                BoxPart::Direction => Some(&mut o.direction),
                BoxPart::Bottom | BoxPart::Top => None,
            };
            if let Some(value) = turned {
                *value = self.handle_preferences.round_to_snap_angle(*value);
            }
        }
        let status = format!(
            "Bend++: Strength {:.1}°, Direction {:.1}°, box {}",
            o.strength,
            o.direction,
            workspace::number_text(o.area.length(), " m")
        );
        if self.run_ok(Command::Preview(params)) {
            self.clear_fields();
            self.status = status;
        }
    }

    /// Strength from a drag of the ball: the way the bend leans adds, so the
    /// end keeps up with the pointer at first. Looking along the lean, left
    /// and right do it.
    fn ball_degrees(&self, o: &BendBoxOptions, start: Pos2, pos: Pos2, r: Rect) -> f64 {
        let at = o.area.end(o.moving_end_is_top());
        let Some(travel) = self.travel_along(at, o.area.direction(o.direction), start, pos, r)
        else {
            return sideways_degrees(start, pos);
        };
        // A small turn of an arc of length l moves its end by l x turn / 2;
        // the Center origins turn half as far over half the length.
        let share = if o.start() == o.area.center { 8. } else { 2. };
        (travel / o.area.length() * share).to_degrees()
    }

    /// Direction from a drag of the ring: how far the pointer went the way
    /// the ring runs where it was grabbed.
    fn ring_degrees(&self, o: &BendBoxOptions, start: Pos2, pos: Pos2, r: Rect) -> f64 {
        let ring = self.bend_box_ring(o, r);
        let Some(piece) = ring.windows(2).min_by(|a, b| {
            let near = |s: &[Pos2]| input::segment_distance(start, s[0], s[1]);
            near(a).total_cmp(&near(b))
        }) else {
            return 0.;
        };
        let radius = RING_PIXELS * self.handle_scale_at(o.start()) as f64;
        let along = (piece[1] - piece[0]).normalized();
        ((pos - start).dot(along) as f64 / radius).to_degrees()
    }

    pub(crate) fn draw_bend_box(&self, painter: &Painter, r: Rect, hover: Option<Pos2>) {
        let Some(o) = self.bend_box_params().map(|p| p.bend_box) else {
            return;
        };
        let dragging = self.navigation.as_ref().and_then(|g| match &g.kind {
            input::GestureKind::DeformBox(drag) => Some(drag.part),
            _ => None,
        });
        let lit = dragging.or_else(|| hover.and_then(|h| self.bend_box_hit(h, r)));
        let [end_colour, ball_colour, ring_colour] = palette::handles();
        let colour = |part: BoxPart, normal: Color32| {
            if lit == Some(part) {
                palette::handle_active()
            } else {
                normal
            }
        };
        let width = self.handle_preferences.line_width;
        // The box where it started, then bent.
        let bent = o.strength != 0.;
        let line = ring_colour;
        let faint = Stroke::new(
            1_f32,
            if bent {
                line.gamma_multiply(START_BOX_OPACITY)
            } else {
                line
            },
        );
        for edge in outline(&o.area, |p| p) {
            self.draw_world_line(painter, r, &edge, faint);
        }
        if bent {
            for edge in outline(&o.area, |p| o.place_on_box(p)) {
                self.draw_world_line(painter, r, &edge, Stroke::new(1_f32, line));
            }
        }
        // The ring and the arrow of the way it leans.
        let ring = Stroke::new(width, colour(BoxPart::Direction, ring_colour));
        painter.add(Shape::line(self.bend_box_ring(&o, r), ring));
        if let Some(radius) = self.bend_box_ring_radius(&o, r)
            && let Some((from, _)) = self.camera.project(o.start(), r)
            && let Some((to, _)) = self
                .camera
                .project(o.start() + o.area.direction(o.direction) * radius, r)
        {
            painter.arrow(from, to - from, ring);
        }
        // The square ends and the ball on its stalk.
        let screen = |p: DVec3| self.camera.project(p, r).map(|(at, _)| at);
        for (part, top) in [(BoxPart::Bottom, false), (BoxPart::Top, true)] {
            let end = o.area.end(top);
            if let Some(at) = screen(end) {
                let half = END_HALF * self.handle_scale_at(end);
                let square = Rect::from_center_size(at, Vec2::splat(half * 2.));
                painter.rect_filled(square, 0., colour(part, end_colour));
            }
        }
        if let Some(ball) = self.bend_box_ball(&o, r)
            && let Some(at) = screen(ball)
        {
            let paint = colour(BoxPart::Strength, ball_colour);
            if let Some(end) = screen(o.place_on_box(o.area.end(o.moving_end_is_top()))) {
                painter.line_segment([end, at], Stroke::new(width, paint));
            }
            painter.circle_filled(at, BALL_RADIUS * self.handle_scale_at(ball), paint);
        }
    }
}

/// Degrees for a sideways drag: right adds, left takes away.
fn sideways_degrees(start: Pos2, pos: Pos2) -> f64 {
    ((pos.x - start.x) as f64 * RADIANS_PER_POINT).to_degrees()
}
