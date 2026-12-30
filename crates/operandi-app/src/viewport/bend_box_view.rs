//! Bend++ in the view (`operandi_core::deformers::{bend_box, bend_rings}`):
//! the box it is fitted to, the curve up its middle and the handles.
//!
//! - The box: thin where it started, and drawn in its new shape.
//! - A ball past the moving end: drag it the way it leans for Strength.
//! - The curve, with a ring at each end of the box and wherever the user
//!   put one. Dragging it slides the whole box across the view (Jason,
//!   2026-12-30); a double-click on it adds a ring there.
//! - Each ring: its red square slides it along the box (an end's moves the
//!   box's end), the green square, a quarter turn from the arrow, makes the
//!   mesh wider or narrower there, and the ring itself turns. On the end
//!   that stays put that is Direction; on a ring between the ends it turns
//!   the bend from there on, for S-curves; on the far end it is Twist
//!   (Jason, 2026-12-30). A ring between the ends twists from the panel.
//! - Off the handles, a left or right drag sets Strength (UIC-76), at the
//!   rate Bend's own ring takes. A click without a drag starts the bend at
//!   that spot on the mesh (Jason, 2026-12-30; an exception to UIC-77), and
//!   in empty space does nothing. On a ring it makes that ring the current
//!   one.
use super::deform_box_view::outline;
use super::*;
use crate::controls::percent_snap;
use operandi_core::{BendBoxOptions, BendRings};

/// A ring's least radius on screen at Handle Scale 1: Bend's.
const RING_PIXELS: f64 = 72.;
/// A ring at 100 % is never wider than this share of the view, so its
/// handles stay in reach close up.
const RING_VIEW_SHARE: f64 = 0.35;
/// Points per ring.
const RING_SEGMENTS: usize = 64;
/// How near (points) a press must land to grab a ring or the curve.
const RING_GRAB: f32 = 6.;
/// The green square's least distance from the middle, on screen, so a ring
/// sized to nothing can still be grabbed.
const SIZE_LEAST_PIXELS: f64 = 20.;
/// A green square that shows nearer the middle than this share of the
/// ring's width points at the camera, and moves on round the ring.
const SIZE_EDGE_ON: f32 = 0.3;
/// How far past the box's end the Strength ball sits, on screen.
const BALL_OFFSET_PIXELS: f64 = 34.;
const BALL_RADIUS: f32 = 6.;
/// The ball follows the pointer when the end goes at least this share of
/// the box's length per radian of Strength.
const BALL_LEAST_TRAVEL: f64 = 0.05;
/// Half the side of a square handle.
const SQUARE_HALF: f32 = 5.;
/// Pieces the curve is drawn in.
const CURVE_SEGMENTS: usize = 48;
/// A ring's opacity when it isn't the current one.
const OTHER_RING_OPACITY: f32 = 0.55;
/// How far outside a ring's line the pointer can go before the handles it
/// brought up go away again.
const RING_KEEP: f32 = 24.;
/// Strength per point of a sideways drag: 100 points turn 1 radian.
const RADIANS_PER_POINT: f64 = 0.01;

/// The part of the handles a press or the pointer is on. Rings count from
/// the bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BoxPart {
    Strength,
    /// A ring's green square.
    Size(usize),
    /// A ring's middle: slides it, or moves the box's end.
    Middle(usize),
    /// A ring's line: turns.
    Turn(usize),
    /// The curve, at this share of the box's length.
    Curve(f64),
    /// Off the handles: a sideways drag sets Strength.
    Off,
}
impl BoxPart {
    fn ring(self) -> Option<usize> {
        match self {
            Self::Size(i) | Self::Middle(i) | Self::Turn(i) => Some(i),
            Self::Strength | Self::Curve(_) | Self::Off => None,
        }
    }
}

/// What a Bend++ press drags, from the parameters at the press.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BoxDrag {
    pub base: Parameters,
    pub part: BoxPart,
}

/// What turning a ring's line does.
#[derive(Clone, Copy, PartialEq)]
enum Turning {
    /// The whole bend: the end that stays.
    Direction,
    /// The bend from here on: a ring between the ends.
    FromHere,
    /// The mesh: the end that moves.
    Twist,
}
fn turning(o: &BendBoxOptions, index: usize) -> Turning {
    if index == o.start_ring() {
        Turning::Direction
    } else if o.rings.is_end(index) {
        Turning::Twist
    } else {
        Turning::FromHere
    }
}

/// Where ring `index`'s arrow points, in degrees round the Axis.
fn arrow_degrees(o: &BendBoxOptions, index: usize) -> f64 {
    let leans = o.direction_at(index);
    if turning(o, index) == Turning::Twist {
        leans + o.rings.list[index].twist
    } else {
        leans
    }
}

/// The rings with the current one first: it is on top.
fn current_first(rings: &BendRings) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(rings.current).chain((0..rings.list.len()).filter(|&i| i != rings.current))
}

impl Operandi {
    pub(crate) fn bend_box_params(&self) -> Option<Parameters> {
        self.editor
            .session
            .live
            .as_ref()
            .filter(|l| l.tool == Tool::BendBox && !self.editor.is_armed())
            .map(|l| l.params.clone())
    }

    fn on_screen(&self, at: DVec3, r: Rect) -> Option<Pos2> {
        self.camera.project(at, r).map(|(p, _)| p)
    }

    /// Ring `index`'s radius in the scene at 100 %: round the box, within
    /// what is easy to grab.
    fn bend_ring_radius(&self, o: &BendBoxOptions, index: usize, r: Rect) -> Option<f64> {
        let at = o.on_curve(o.rings.list[index].at, DVec3::ZERO);
        let metre = self.metres_per_point_at(at, r)?;
        let least = RING_PIXELS * self.handle_scale_at(at) as f64;
        let most = (r.width().min(r.height()) as f64 * RING_VIEW_SHARE).max(least);
        let corner = o.area.at(0., 1., 1.) - o.area.center;
        Some(corner.length().clamp(least * metre, most * metre))
    }

    /// Ring `index` as a screen polyline, closed.
    pub(crate) fn bend_box_ring(&self, o: &BendBoxOptions, index: usize, r: Rect) -> Vec<Pos2> {
        let Some(radius) = self.bend_ring_radius(o, index, r) else {
            return Vec::new();
        };
        let ring = o.rings.list[index];
        let placer = o.placer();
        (0..=RING_SEGMENTS)
            .filter_map(|i| {
                let degrees = i as f64 * 360. / RING_SEGMENTS as f64;
                let out = o.area.direction(degrees) * (radius * ring.size);
                self.on_screen(placer.on_curve(ring.at, out), r)
            })
            .collect()
    }

    /// The way ring `index`'s green square lies from its middle, one ring
    /// radius long at 100 %: a quarter turn from the arrow, or half a turn
    /// where that points at the camera.
    fn bend_size_direction(&self, o: &BendBoxOptions, index: usize, r: Rect) -> Option<DVec3> {
        let radius = self.bend_ring_radius(o, index, r)?;
        let at = o.rings.list[index].at;
        let middle = self.on_screen(o.on_curve(at, DVec3::ZERO), r)?;
        let metre = self.metres_per_point_at(o.on_curve(at, DVec3::ZERO), r)?;
        let out = |turn: f64| o.area.direction(arrow_degrees(o, index) + turn) * radius;
        let quarter = out(90.);
        let shown = self.on_screen(o.on_curve(at, quarter), r)?.distance(middle);
        Some(if shown < (radius / metre) as f32 * SIZE_EDGE_ON {
            out(180.)
        } else {
            quarter
        })
    }

    /// Ring `index`'s green square in the scene.
    pub(crate) fn bend_size_square(
        &self,
        o: &BendBoxOptions,
        index: usize,
        r: Rect,
    ) -> Option<DVec3> {
        let ring = o.rings.list[index];
        let out = self.bend_size_direction(o, index, r)?;
        let metre = self.metres_per_point_at(o.on_curve(ring.at, DVec3::ZERO), r)?;
        let least = SIZE_LEAST_PIXELS * metre / out.length();
        Some(o.on_curve(ring.at, out * ring.size.max(least)))
    }

    /// The curve up the middle as screen points with their shares of the
    /// box's length.
    fn bend_curve(&self, o: &BendBoxOptions, r: Rect) -> Vec<(f64, Pos2)> {
        let placer = o.placer();
        (0..=CURVE_SEGMENTS)
            .filter_map(|i| {
                let share = i as f64 / CURVE_SEGMENTS as f64;
                Some((
                    share,
                    self.on_screen(placer.on_curve(share, DVec3::ZERO), r)?,
                ))
            })
            .collect()
    }

    /// Where on the curve `pos` is, as a share of the box's length.
    fn bend_curve_hit(&self, o: &BendBoxOptions, pos: Pos2, r: Rect) -> Option<f64> {
        let curve = self.bend_curve(o, r);
        let (piece, distance) = curve
            .windows(2)
            .map(|s| (s, input::segment_distance(pos, s[0].1, s[1].1)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let [(from, a), (to, b)] = [piece[0], piece[1]];
        let along = b - a;
        let t = (pos - a).dot(along) / along.length_sq().max(f32::EPSILON);
        (distance <= RING_GRAB).then(|| from + (to - from) * t.clamp(0., 1.) as f64)
    }

    /// The Strength ball's place in the scene: past the moving end, bent
    /// along with it.
    pub(crate) fn bend_box_ball(&self, o: &BendBoxOptions, r: Rect) -> Option<DVec3> {
        let top = o.moving_end_is_top();
        let share = if top { 1. } else { 0. };
        let end = o.on_curve(share, DVec3::ZERO);
        let past = self.metres_per_point_at(end, r)?
            * BALL_OFFSET_PIXELS
            * self.handle_scale_at(end) as f64
            / o.area.length();
        let share = if top { share + past } else { share - past };
        Some(o.on_curve(share, DVec3::ZERO))
    }

    /// Which handle is under `pos`; `None` off them all.
    pub(crate) fn bend_box_hit(&self, pos: Pos2, r: Rect) -> Option<BoxPart> {
        let o = self.bend_box_params()?.bend_box;
        let grab = (self.handle_preferences.point_hit_size / 2.).max(BALL_RADIUS + 2.);
        let on = |at: DVec3| {
            self.on_screen(at, r)
                .is_some_and(|p| p.distance(pos) <= grab)
        };
        if self.bend_box_ball(&o, r).is_some_and(on) {
            return Some(BoxPart::Strength);
        }
        let rings = || current_first(&o.rings);
        let size = |&i: &usize| self.bend_size_square(&o, i, r).is_some_and(on);
        if let Some(i) = rings().find(size) {
            return Some(BoxPart::Size(i));
        }
        let middle = |&i: &usize| on(o.on_curve(o.rings.list[i].at, DVec3::ZERO));
        if let Some(i) = rings().find(middle) {
            return Some(BoxPart::Middle(i));
        }
        let line = |&i: &usize| {
            self.bend_box_ring(&o, i, r)
                .windows(2)
                .any(|s| input::segment_distance(pos, s[0], s[1]) <= RING_GRAB)
        };
        if let Some(i) = rings().find(line) {
            return Some(BoxPart::Turn(i));
        }
        self.bend_curve_hit(&o, pos, r).map(BoxPart::Curve)
    }

    /// UIC-05: what dragging the handle under the pointer does.
    pub(crate) fn bend_box_tooltip(&self, pos: Pos2, r: Rect) -> Option<&'static str> {
        let part = self.bend_box_hit(pos, r)?;
        let o = self.bend_box_params()?.bend_box;
        Some(match part {
            BoxPart::Strength => {
                "Strength: drag to bend. Ctrl-drag: turn in steps of Rotation Snap Angle."
            }
            BoxPart::Size(_) => {
                "Size: drag out or in to make the mesh wider or narrower at this ring. Ctrl-drag: steps of 5 %."
            }
            BoxPart::Middle(i) if o.rings.is_end(i) => {
                "Box end: drag along the box to set where the bend starts or stops."
            }
            BoxPart::Middle(_) => "Ring: drag to slide it along the curve.",
            BoxPart::Turn(i) => match turning(&o, i) {
                Turning::Direction => {
                    "Direction: drag round to turn the way it bends. Ctrl-drag: turn in steps of Rotation Snap Angle."
                }
                Turning::FromHere => {
                    "Turn: drag round to bend another way from this ring on; half round makes an S. Ctrl-drag: turn in steps of Rotation Snap Angle."
                }
                Turning::Twist => {
                    "Twist: drag round to twist the mesh at this ring. Ctrl-drag: turn in steps of Rotation Snap Angle."
                }
            },
            BoxPart::Curve(_) => {
                "Curve: drag to move the whole box. Double-click to add a ring here."
            }
            BoxPart::Off => return None,
        })
    }

    /// The second press of a double-click on the curve adds a ring there,
    /// which the same press can slide. Any other press is remembered as a
    /// possible first one and falls through.
    pub(super) fn bend_curve_double_click(
        &mut self,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        now: f64,
        delay: f64,
    ) -> Option<input::GestureKind> {
        let mut params = self.bend_box_params()?;
        let Some(BoxPart::Curve(share)) = self.bend_box_hit(pos, r).filter(|_| mods.is_none())
        else {
            self.last_curve_press = None;
            return None;
        };
        let (first_time, first_pos) = self.last_curve_press.replace((now, pos))?;
        if now - first_time > delay || first_pos.distance(pos) > EDGE_DOUBLE_CLICK_DISTANCE {
            return None;
        }
        // A third press starts over.
        self.last_curve_press = None;
        if let Err(why) = params.bend_box.rings.add(share) {
            self.status = why.to_string();
            return Some(input::GestureKind::Blocked);
        }
        let added = params.bend_box.rings.current;
        if !self.run_ok(Command::Preview(params.clone())) {
            return Some(input::GestureKind::Blocked);
        }
        self.clear_fields();
        self.status = ring_status(&params.bend_box);
        Some(input::GestureKind::DeformBox(BoxDrag {
            base: params,
            part: BoxPart::Middle(added),
        }))
    }

    /// A plain or Ctrl press with Bend++ live. The mesh doesn't change until
    /// it moves; a press on a ring makes it current.
    pub(crate) fn begin_bend_box(&mut self, pos: Pos2, r: Rect) -> input::GestureKind {
        let Some(mut base) = self.bend_box_params() else {
            return input::GestureKind::Blocked;
        };
        self.clear_fields();
        let part = self.bend_box_hit(pos, r).unwrap_or(BoxPart::Off);
        if let Some(ring) = part.ring()
            && ring != base.bend_box.rings.current
        {
            base.bend_box.rings.current = ring;
            if self.run_ok(Command::Preview(base.clone())) {
                self.status = ring_status(&base.bend_box);
            }
        }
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
        let base = &drag.base.bend_box;
        let o = &mut params.bend_box;
        let turned = |degrees: f64| {
            if ctrl {
                self.handle_preferences.round_to_snap_angle(degrees)
            } else {
                degrees
            }
        };
        match drag.part {
            BoxPart::Strength => {
                o.strength = turned(o.strength + self.ball_degrees(base, start, pos, r));
            }
            BoxPart::Off => {
                o.strength = turned(o.strength + sideways_degrees(start, pos));
            }
            BoxPart::Curve(share) => {
                let at = base.on_curve(share, DVec3::ZERO);
                let Some(by) = self.travel_across_view(at, start, pos, r) else {
                    return;
                };
                o.area.center += by;
            }
            BoxPart::Turn(i) => {
                let by = self.ring_degrees(base, i, start, pos, r);
                let degrees = match turning(base, i) {
                    Turning::Direction => &mut o.direction,
                    Turning::FromHere => &mut o.rings.list[i].turn,
                    Turning::Twist => &mut o.rings.list[i].twist,
                };
                *degrees = turned(*degrees + by);
            }
            BoxPart::Size(i) => {
                let mut size = base.rings.list[i].size + self.size_travel(base, i, start, pos, r);
                if ctrl {
                    size = percent_snap::snap_ctrl(size, 0.01);
                }
                o.rings.list[i].size = size.max(0.);
            }
            BoxPart::Middle(i) => {
                let share = base.rings.list[i].at;
                let at = base.on_curve(share, DVec3::ZERO);
                let along = base.curve_direction(share);
                let Some(by) = self.travel_along(at, along, start, pos, r) else {
                    self.status =
                        "The box points at you here; orbit a little to drag along it".into();
                    return;
                };
                if base.rings.is_end(i) {
                    o.area = base.area.with_end_moved(i > 0, by);
                } else {
                    o.rings.slide(i, share + by / base.area.length());
                }
            }
        }
        let status = if drag.part.ring().is_some_and(|i| match drag.part {
            BoxPart::Turn(_) => i != base.start_ring(),
            BoxPart::Middle(_) => !base.rings.is_end(i),
            _ => true,
        }) {
            ring_status(o)
        } else {
            format!(
                "Bend++: Strength {:.1}°, Direction {:.1}°, box {}",
                o.strength,
                o.direction,
                workspace::number_text(o.area.length(), " m")
            )
        };
        let folds = if o.may_fold() {
            " (may fold through itself)"
        } else {
            ""
        };
        if self.run_ok(Command::Preview(params)) {
            self.clear_fields();
            self.status = status + folds;
        }
    }

    /// The release of a plain click (no drag) with Bend++ live: off the
    /// handles, the bend starts at that spot on the mesh. The bend so far is
    /// kept and follows.
    pub(super) fn bend_box_click(&mut self, drag: &BoxDrag, pos: Pos2, r: Rect) {
        if drag.part != BoxPart::Off || self.surface_point_at(pos, r).is_none() {
            return;
        }
        // CS-10: on a snap target when snapping finds one.
        let Some(at) = self.click_point(pos, r) else {
            return;
        };
        match self.editor.bend_box_started_at(at) {
            Ok(started) => {
                // From the press: the hand's shake isn't a bend.
                let mut params = drag.base.clone();
                params.bend_box.area = started.area;
                if self.run_ok(Command::Preview(params)) {
                    self.clear_fields();
                    self.status = "Bend++: the bend starts here; drag to bend".into();
                }
            }
            Err(why) => self.status = why.to_string(),
        }
    }

    /// Strength from a drag of the ball: the way a small bend takes the end
    /// adds, so it keeps up with the pointer at first. Looking along that,
    /// left and right do it; so too when rings turn the bend back on itself
    /// and the end hardly goes anywhere.
    fn ball_degrees(&self, o: &BendBoxOptions, start: Pos2, pos: Pos2, r: Rect) -> f64 {
        let at = o.area.end(o.moving_end_is_top());
        let way = o.end_travel();
        let rate = way.length();
        let travel = (rate > o.area.length() * BALL_LEAST_TRAVEL)
            .then(|| self.travel_along(at, way / rate, start, pos, r))
            .flatten();
        travel.map_or_else(
            || sideways_degrees(start, pos),
            |travel| (travel / rate).to_degrees(),
        )
    }

    /// A turn from a drag of ring `index`: how far the pointer went the way
    /// the ring runs where it was grabbed.
    fn ring_degrees(
        &self,
        o: &BendBoxOptions,
        index: usize,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) -> f64 {
        let ring = self.bend_box_ring(o, index, r);
        let Some(piece) = ring.windows(2).min_by(|a, b| {
            let near = |s: &[Pos2]| input::segment_distance(start, s[0], s[1]);
            near(a).total_cmp(&near(b))
        }) else {
            return 0.;
        };
        let at = o.on_curve(o.rings.list[index].at, DVec3::ZERO);
        let (Some(radius), Some(metre)) = (
            self.bend_ring_radius(o, index, r),
            self.metres_per_point_at(at, r),
        ) else {
            return 0.;
        };
        // A small ring turns no faster than the least one would.
        let shown = (radius * o.rings.list[index].size / metre).max(RING_PIXELS);
        let along = (piece[1] - piece[0]).normalized();
        ((pos - start).dot(along) as f64 / shown).to_degrees()
    }

    /// How much ring `index`'s Size changes when its green square goes from
    /// `start` to `pos`: the square keeps up with the pointer.
    fn size_travel(
        &self,
        o: &BendBoxOptions,
        index: usize,
        start: Pos2,
        pos: Pos2,
        r: Rect,
    ) -> f64 {
        let at = o.rings.list[index].at;
        let ends = self.bend_size_direction(o, index, r).and_then(|out| {
            Some((
                self.on_screen(o.on_curve(at, DVec3::ZERO), r)?,
                self.on_screen(o.on_curve(at, out), r)?,
            ))
        });
        let Some((middle, full)) = ends else {
            return 0.;
        };
        let out = full - middle;
        if out.length() < 1. {
            return 0.;
        }
        ((pos - start).dot(out) / out.length_sq()) as f64
    }

    /// The ring whose handles the pointer brings up: the one it is on, then
    /// that one still while the pointer is in or near it, so they don't
    /// vanish on the way from the red square to the green one (Jason,
    /// 2026-12-30).
    fn ring_pointed_at(
        &self,
        o: &BendBoxOptions,
        r: Rect,
        hover: Option<Pos2>,
        lit: Option<BoxPart>,
    ) -> Option<usize> {
        let on = match lit {
            Some(BoxPart::Size(i) | BoxPart::Middle(i) | BoxPart::Turn(i)) => Some(i),
            _ => None,
        };
        // Another view, or a drag, leaves the last one as it was.
        let Some(at) = hover else {
            return on;
        };
        let last = self.bend_ring_pointed.get();
        let kept = last.filter(|&i| i < o.rings.list.len()).filter(|&i| {
            // Another ring's line may cross the way to the green square.
            let crossing = matches!(lit, Some(BoxPart::Turn(other)) if other != i);
            if crossing {
                self.on_size_arm(o, i, at, r)
            } else {
                on.is_none() && near_ring(&self.bend_box_ring(o, i, r), at)
            }
        });
        let pointed = kept.or(on);
        self.bend_ring_pointed.set(pointed);
        pointed
    }

    /// Whether `pos` is on the line from ring `index`'s middle to its green
    /// square.
    fn on_size_arm(&self, o: &BendBoxOptions, index: usize, pos: Pos2, r: Rect) -> bool {
        let middle = o.on_curve(o.rings.list[index].at, DVec3::ZERO);
        let ends = self.on_screen(middle, r).zip(
            self.bend_size_square(o, index, r)
                .and_then(|p| self.on_screen(p, r)),
        );
        ends.is_some_and(|(a, b)| input::segment_distance(pos, a, b) <= RING_GRAB)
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
        if o.show_box {
            self.draw_bend_outline(painter, r, &o);
        }
        let [_, ball_colour, _] = palette::handles();
        let colour = |on: bool, normal: Color32| {
            if on { palette::handle_active() } else { normal }
        };
        // The curve, on to the ball.
        let width = self.handle_preferences.line_width;
        let on_curve = matches!(lit, Some(BoxPart::Curve(_)));
        let curve = Stroke::new(width, colour(on_curve, ball_colour));
        let points = self.bend_curve(&o, r).into_iter().map(|(_, p)| p);
        painter.add(Shape::line(points.collect(), curve));
        // The current ring draws last, on top of any it overlaps.
        let mut rings: Vec<usize> = current_first(&o.rings).collect();
        rings.reverse();
        let pointed = self.ring_pointed_at(&o, r, hover, lit);
        for index in rings {
            let handles = index == o.rings.current || pointed == Some(index);
            self.draw_bend_ring(painter, r, &o, index, lit, handles);
        }
        if let Some(ball) = self.bend_box_ball(&o, r)
            && let Some(at) = self.on_screen(ball, r)
        {
            let paint = colour(lit == Some(BoxPart::Strength), ball_colour);
            let end = if o.moving_end_is_top() { 1. } else { 0. };
            if let Some(end) = self.on_screen(o.on_curve(end, DVec3::ZERO), r) {
                painter.line_segment([end, at], Stroke::new(width, paint));
            }
            painter.circle_filled(at, BALL_RADIUS * self.handle_scale_at(ball), paint);
        }
    }

    /// The box in its new shape.
    fn draw_bend_outline(&self, painter: &Painter, r: Rect, o: &BendBoxOptions) {
        let [_, _, line] = palette::handles();
        let placer = o.placer();
        for edge in outline(&o.area, |p| placer.place_on_box(p)) {
            self.draw_world_line(painter, r, &edge, Stroke::new(1_f32, line));
        }
    }

    /// Ring `index`: its line and red middle; on the current ring and the
    /// one under the pointer also its arrow and green square (Jason,
    /// 2026-12-30: all of them at once was a lot).
    fn draw_bend_ring(
        &self,
        painter: &Painter,
        r: Rect,
        o: &BendBoxOptions,
        index: usize,
        lit: Option<BoxPart>,
        handles: bool,
    ) {
        let [middle_colour, size_colour, ring_colour] = palette::handles();
        let current = index == o.rings.current;
        let colour = |part: BoxPart, normal: Color32| {
            if lit == Some(part) {
                palette::handle_active()
            } else if current {
                normal
            } else {
                normal.gamma_multiply(OTHER_RING_OPACITY)
            }
        };
        let width = self.handle_preferences.line_width * if current { 1.5 } else { 1. };
        let ring = o.rings.list[index];
        let middle = o.on_curve(ring.at, DVec3::ZERO);
        let line = Stroke::new(width, colour(BoxPart::Turn(index), ring_colour));
        painter.add(Shape::line(self.bend_box_ring(o, index, r), line));
        let Some(from) = self.on_screen(middle, r) else {
            return;
        };
        if handles && let Some(radius) = self.bend_ring_radius(o, index, r) {
            let out = o.area.direction(arrow_degrees(o, index)) * (radius * ring.size);
            if let Some(to) = self.on_screen(o.on_curve(ring.at, out), r) {
                painter.arrow(from, to - from, line);
            }
        }
        let square = |at: Pos2, paint: Color32| {
            let half = SQUARE_HALF * self.handle_scale_at(middle);
            painter.rect_filled(
                Rect::from_center_size(at, Vec2::splat(half * 2.)),
                0.,
                paint,
            );
        };
        if handles
            && let Some(at) = self
                .bend_size_square(o, index, r)
                .and_then(|p| self.on_screen(p, r))
        {
            let paint = colour(BoxPart::Size(index), size_colour);
            painter.line_segment([from, at], Stroke::new(1_f32, paint));
            square(at, paint);
        }
        square(from, colour(BoxPart::Middle(index), middle_colour));
    }
}

/// Whether `pos` is inside the closed screen line `ring` or near it.
fn near_ring(ring: &[Pos2], pos: Pos2) -> bool {
    let mut inside = false;
    for s in ring.windows(2) {
        let (a, b) = (s[0], s[1]);
        if input::segment_distance(pos, a, b) <= RING_KEEP {
            return true;
        }
        if (a.y > pos.y) != (b.y > pos.y) && pos.x < a.x + (b.x - a.x) * (pos.y - a.y) / (b.y - a.y)
        {
            inside = !inside;
        }
    }
    inside
}

/// The status line for the current ring.
fn ring_status(o: &BendBoxOptions) -> String {
    let ring = o.rings.picked();
    let turn = if o.rings.is_end(o.rings.current) {
        String::new()
    } else {
        format!("Turn {:.1}°, ", ring.turn)
    };
    format!(
        "Bend++: ring {} at {:.0} %, Size {:.0} %, {turn}Twist {:.1}°",
        o.rings.current,
        ring.at * 100.,
        ring.size * 100.,
        ring.twist
    )
}

/// Degrees for a sideways drag: right adds, left takes away.
fn sideways_degrees(start: Pos2, pos: Pos2) -> f64 {
    ((pos.x - start.x) as f64 * RADIANS_PER_POINT).to_degrees()
}
