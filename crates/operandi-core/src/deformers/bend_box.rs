//! Bend++ (`operandi.bendBox`, Jason 2026-12-29): a pilot of a box-driven
//! Bend beside the ordinary one (`bend.rs`, which it leaves alone). If
//! testers like it, it replaces Bend and takes its name.
//!
//! The behaviour follows the public help page of another application's Bend
//! deformer: a box fitted to the object, a Strength and a Direction with a
//! handle each, the modes Limited, Within Box and Unlimited, and an Origin
//! (Bottom, Top, Center C-Shape, Center S-Shape). What that page leaves open,
//! and what is Operandi's own choice, is in docs/questions/bend-plus-plus.md.
//!
//! The box's Axis curls onto a circle and keeps its length: Strength is how
//! far the box turns from one end to the other. Its moving end leans toward
//! Direction.
//!
//! Before it bends, the rings along the box (`bend_rings.rs`) widen, narrow
<<<<<<< HEAD
//! and twist it.
use crate::deformers::bend_rings::{BendRings, RingReach, RingShape};
=======
//! and twist it. They can also bend it less in places (`bend_curve.rs`).
use crate::deformers::bend_curve::BendCurve;
use crate::deformers::bend_rings::{BendRings, RingShape, bend_blend};
>>>>>>> bend-plus-plus-rings
use crate::deformers::deform_box::DeformBox;
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use std::collections::BTreeSet;

/// Less bend than this (radians) changes nothing.
const NO_BEND: f64 = 1e-12;
/// Places along the box where [`BendBoxOptions::may_fold`] looks, besides
/// the rings.
const FOLD_CHECKS: usize = 32;
/// Places per box length where [`BendBoxOptions::share_at`] looks, and how
/// many box lengths past each end.
const SHARE_CHECKS: i32 = 48;
const SHARE_REACH: i32 = 1;
/// The start stays this share of the box's length short of the far end.
const START_ROOM: f64 = 0.01;
/// How far past an end ring a point still counts as level with it, as a
/// share of the box's length: only for rounding.
const LEVEL_WITH_RING: f64 = 1e-6;

/// What happens to points outside the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BendMode {
    /// The part between the box's ends bends; the rest follows along
    /// straight.
    #[default]
    Limited,
    /// Only points in the box bend; the rest stay put.
    WithinBox,
    /// Everything bends, the box only sets how tightly.
    Unlimited,
}

/// Where in the box the bend starts: the part that stays where it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BendOrigin {
    #[default]
    Bottom,
    Top,
    /// Both halves lean the same way.
    CenterC,
    /// The halves lean opposite ways.
    CenterS,
}

/// Bend++'s settings, in world space.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BendBoxOptions {
    pub area: DeformBox,
    /// Degrees the box turns from end to end.
    pub strength: f64,
    /// Degrees round the box's Axis: the way the bend leans.
    pub direction: f64,
    pub mode: BendMode,
    pub origin: BendOrigin,
    /// Size, twist and bend along the box.
    pub rings: BendRings,
    /// Whether the views draw the box's outline; the handles always show.
    pub show_box: bool,
}

impl BendBoxOptions {
    pub fn validate(&self) -> Result<()> {
        if !(self.strength.is_finite() && self.direction.is_finite()) {
            return Err("Bend++ values must be finite".into());
        }
        self.rings.validate()?;
        self.area.validate()
    }

    /// Where the bend starts, on the box's Axis.
    pub fn start(&self) -> DVec3 {
        match self.origin {
            BendOrigin::Bottom => self.area.end(false),
            BendOrigin::Top => self.area.end(true),
            BendOrigin::CenterC | BendOrigin::CenterS => self.area.center,
        }
    }

    /// The end the Strength handle sits on: the one that moves (the top
    /// with a Center origin).
    pub fn moving_end_is_top(&self) -> bool {
        self.origin != BendOrigin::Top
    }

    /// These settings ready to move many points.
    pub fn placer(&self) -> BendPlacer<'_> {
        BendPlacer {
            options: self,
            rings: (!self.rings.is_plain()).then(|| RingShape::new(&self.rings)),
            curve: self.curve(),
            bottom: self.area.end(false),
            up: self.area.along(),
            length: self.area.length(),
        }
    }

    /// How strongly the current ring acts on points, ready for many.
    pub(crate) fn reach(&self) -> BendReach<'_> {
        BendReach {
            placer: self.placer(),
            share: RingReach::new(&self.rings),
        }
    }

    /// These settings with what [`Self::reach`] doesn't read at its start
    /// value.
    pub(crate) fn for_reach(&self) -> Self {
        let mut o = Self {
            strength: 0.,
            direction: 0.,
            show_box: false,
            ..self.clone()
        };
        for ring in &mut o.rings.list {
            (ring.size, ring.twist, ring.bend) = (1., 0., 1.);
        }
        o
    }

    /// Where world point `p` goes. For more than a few points keep the
    /// [`Self::placer`].
    pub fn place(&self, p: DVec3) -> DVec3 {
        self.placer().place(p)
    }

    /// Where a step `out` from the box's middle line, at `share` (0 bottom
    /// to 1 top) of its length, ends up when only the bend acts: what the
    /// curve and the rings are drawn with.
    /// For more than a few points keep the [`Self::placer`].
    pub fn on_curve(&self, share: f64, out: DVec3) -> DVec3 {
        self.placer().on_curve(share, out)
    }

    /// The way the curve runs at `share`, from the bottom to the top.
    pub fn curve_direction(&self, share: f64) -> DVec3 {
        self.placer().curve_direction(share)
    }

    /// The curve, where the rings bend it by different amounts.
    fn curve(&self) -> Option<BendCurve> {
        let turn = self.strength.to_radians();
        if self.rings.bend_evenly() || turn.abs() < NO_BEND {
            return None;
        }
        let length = self.area.length();
        Some(BendCurve::new(
            &self.rings,
            length,
            turn / length,
            self.start_share(),
            self.origin == BendOrigin::CenterS,
            self.mode == BendMode::Unlimited,
        ))
    }

    /// Where the bend starts, as a share of the box's length.
    fn start_share(&self) -> f64 {
        match self.origin {
            BendOrigin::Bottom => 0.,
            BendOrigin::Top => 1.,
            BendOrigin::CenterC | BendOrigin::CenterS => 0.5,
        }
    }

    /// How far up the box point `p` of the bent mesh was before it bent, as
    /// a share of its length, with how far it is from the curve there. The
    /// rings keep a point at its height, so only the bend matters.
    fn share_at(&self, p: DVec3) -> Option<(f64, f64)> {
        let placer = self.placer();
        let middle = |share: f64| placer.on_curve(share, DVec3::ZERO);
        // How far `p` is ahead of the curve's cross-section at `share`.
        let ahead = |share: f64| (p - middle(share)).dot(placer.curve_direction(share));
        let (low, high) = (-SHARE_REACH as f64, 1. + SHARE_REACH as f64);
        let mut found = Vec::new();
        // Straight on past where it looks.
        let length = self.area.length();
        let (first, last) = (ahead(low), ahead(high));
        if first <= 0. {
            found.push(low + first / length);
        }
        if last >= 0. {
            found.push(high + last / length);
        }
        let share = |i: i32| i as f64 / SHARE_CHECKS as f64;
        for i in -SHARE_REACH * SHARE_CHECKS..(1 + SHARE_REACH) * SHARE_CHECKS {
            let (mut from, mut to) = (share(i), share(i + 1));
            if !(ahead(from) >= 0. && ahead(to) < 0.) {
                continue;
            }
            for _ in 0..f64::MANTISSA_DIGITS {
                let half = (from + to) / 2.;
                if ahead(half) >= 0. {
                    from = half;
                } else {
                    to = half;
                }
            }
            found.push(from);
        }
        found
            .into_iter()
            .map(|s| (s, p.distance(middle(s))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The same bend starting where point `p` of the bent mesh is (Jason,
    /// 2026-12-30). The far end stays where it was before the bend; with a
    /// Center origin the whole box moves along itself. `mirror` is the other
    /// place `p` may stand for, with Symmetry on.
    pub fn started_at(&self, p: DVec3, mirror: Option<DVec3>) -> Result<Self> {
        let (share, _) = [Some(p), mirror]
            .into_iter()
            .flatten()
            .filter_map(|p| self.share_at(p))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .ok_or("The bend can't start there")?;
        let length = self.area.length();
        let mut o = self.clone();
        let room = match self.origin {
            BendOrigin::Bottom => {
                o.area = self.area.with_end_moved(false, share * length);
                1. - share
            }
            BendOrigin::Top => {
                o.area = self.area.with_end_moved(true, (share - 1.) * length);
                share
            }
            BendOrigin::CenterC | BendOrigin::CenterS => {
                o.area.center += self.area.along() * ((share - 0.5) * length);
                1.
            }
        };
        if room < START_ROOM {
            return Err("Click before the far end of the box to start the bend there".into());
        }
        Ok(o)
    }

    /// Whether the box is bent so tightly for its width that its inner side
    /// turns over: what is there would go through itself.
    pub fn may_fold(&self) -> bool {
        let bend_per_metre = self.strength.to_radians() / self.area.length();
        if bend_per_metre == 0. {
            return false;
        }
        let shape = RingShape::new(&self.rings);
        let bend_here = bend_blend(&self.rings);
        let up = self.area.along();
        let lean = self.area.direction(self.direction);
        let checks = (0..=FOLD_CHECKS).map(|i| i as f64 / FOLD_CHECKS as f64);
        checks
            .chain(self.rings.list.iter().map(|r| r.at))
            .any(|share| {
                let leans = if self.origin == BendOrigin::CenterS && share < 0.5 {
                    -bend_per_metre
                } else {
                    bend_per_metre
                };
                let middle = self.area.at(0., 0., 0.);
                [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                    .into_iter()
                    .any(|(side, other)| {
                        let corner = self.area.at(0., side, other) - middle;
                        shape.place(share, corner, up).dot(lean) * leans * bend_here(share) > 1.
                    })
            })
    }

    /// The bend alone, along `curve` where the rings bend by different
    /// amounts.
    fn curl(&self, p: DVec3, curve: Option<&BendCurve>) -> DVec3 {
        let turn = self.strength.to_radians();
        if turn.abs() < NO_BEND {
            return p;
        }
        let up = self.area.along();
        let lean = self.area.direction(self.direction);
        let start = self.start();
        let from = p - start;
        let (height, side) = (from.dot(up), from.dot(lean));
        let across = from - up * height - lean * side;
        let length = self.area.length();
        if let Some(curve) = curve {
            let share = self.start_share() + height / length;
            let (high, sideways) = curve.place(share, side);
            return start + across + up * high + lean * sideways;
        }
        let bend_per_metre = turn / length;
        // Each origin is one or two arcs that start straight at `start`:
        // which way this point's arc runs, which way it leans and how long
        // it is.
        let (runs, leans, reach) = match self.origin {
            BendOrigin::Bottom => (1., 1., length),
            BendOrigin::Top => (-1., 1., length),
            BendOrigin::CenterC if height < 0. => (-1., 1., length / 2.),
            BendOrigin::CenterS if height < 0. => (-1., -1., length / 2.),
            BendOrigin::CenterC | BendOrigin::CenterS => (1., 1., length / 2.),
        };
        let height = height * runs;
        let on_arc = if self.mode == BendMode::Unlimited {
            height
        } else {
            height.clamp(0., reach)
        };
        let beyond = height - on_arc;
        let curve = bend_per_metre * leans;
        let (sin, cos) = (on_arc * curve).sin_cos();
        // `radius - side` round a centre beside the start, then straight on.
        let radius = 1. / curve;
        let high = (radius - side) * sin + beyond * cos;
        let sideways = radius - (radius - side) * cos + beyond * sin;
        start + across + up * (high * runs) + lean * sideways
    }
}

/// [`BendBoxOptions`] with what every point shares worked out once.
pub struct BendPlacer<'a> {
    options: &'a BendBoxOptions,
    /// `None` when the rings change nothing.
    rings: Option<RingShape>,
    /// `None` when the bend is even.
    curve: Option<BendCurve>,
    bottom: DVec3,
    up: DVec3,
    length: f64,
}
impl BendPlacer<'_> {
    /// Where world point `p` goes.
    pub fn place(&self, p: DVec3) -> DVec3 {
        if self.options.mode == BendMode::WithinBox && !self.options.area.contains(p) {
            return p;
        }
        self.place_on_box(p)
    }

    /// [`Self::place`] without the box test, so the box's own outline
    /// follows whatever the Mode.
    pub fn place_on_box(&self, p: DVec3) -> DVec3 {
        let Some(rings) = &self.rings else {
            return self.curl(p);
        };
        let from = p - self.bottom;
        let height = from.dot(self.up);
        if self.stays(height) {
            return p;
        }
        let along = self.up * height;
        let side = rings.place(height / self.length, from - along, self.up);
        self.curl(self.bottom + along + side)
    }

    fn curl(&self, p: DVec3) -> DVec3 {
        self.options.curl(p, self.curve.as_ref())
    }

    /// [`BendBoxOptions::on_curve`].
    pub fn on_curve(&self, share: f64, out: DVec3) -> DVec3 {
        self.curl(self.bottom + self.up * (self.length * share) + out)
    }

    /// [`BendBoxOptions::curve_direction`].
    pub fn curve_direction(&self, share: f64) -> DVec3 {
        let lean = self.options.area.direction(self.options.direction);
        let leans = self.on_curve(share, lean) - self.on_curve(share, DVec3::ZERO);
        leans.cross(self.up.cross(lean)).normalize_or_zero()
    }

    /// Whether a point `height` up from the bottom end is past the end the
    /// bend starts from, where that end's ring doesn't reach either (Jason,
    /// 2026-12-30). Points level with the ring are the ring's.
    fn stays(&self, height: f64) -> bool {
        let slack = self.length * LEVEL_WITH_RING;
        self.options.mode == BendMode::Limited
            && match self.options.origin {
                BendOrigin::Bottom => height < -slack,
                BendOrigin::Top => height > self.length + slack,
                BendOrigin::CenterC | BendOrigin::CenterS => false,
            }
    }
}

/// See [`BendBoxOptions::reach`].
pub(crate) struct BendReach<'a> {
    placer: BendPlacer<'a>,
    share: RingReach,
}
impl BendReach<'_> {
    /// 1 where the current ring sits to 0 where it does nothing, for a
    /// point at `p` in the world before the bend.
    pub fn at(&self, p: DVec3) -> f64 {
        let placer = &self.placer;
        let height = (p - placer.bottom).dot(placer.up);
        let outside =
            placer.options.mode == BendMode::WithinBox && !placer.options.area.contains(p);
        if outside || placer.stays(height) {
            return 0.;
        }
        self.share.value(height / placer.length)
    }
}

/// Bend `points` of `mesh` (local coordinates under `world`) with `place`,
/// a world-space move. With `weights` each point goes its weight's share of
/// the way, as the other Deform tools.
pub(crate) fn move_points(
    mesh: &mut Mesh,
    points: &BTreeSet<u32>,
    world: DMat4,
    weights: Option<&[f64]>,
    place: impl Fn(DVec3) -> DVec3,
) -> Result<()> {
    let determinant = world.determinant();
    if determinant.abs() < 1e-18 || !determinant.is_finite() {
        return Err("Bend++ needs an invertible item transform".into());
    }
    let local = world.inverse();
    for &v in points {
        let Some(p) = mesh.vertices.get_mut(v as usize) else {
            continue;
        };
        let w = weights.map_or(1., |w| w.get(v as usize).copied().unwrap_or(0.));
        let at = world.transform_point3(*p);
        let to = place(at);
        if w == 0. || to == at {
            continue;
        }
        *p = local.transform_point3(at + (to - at) * w);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    /// A 1 x 2 x 1 m box standing on the ground, leaning toward X.
    fn standing(strength: f64) -> BendBoxOptions {
        BendBoxOptions {
            area: DeformBox {
                center: DVec3::Y,
                size: DVec3::new(1., 2., 1.),
                ..Default::default()
            },
            strength,
            ..Default::default()
        }
    }
    fn near(a: DVec3, b: DVec3) {
        assert!((a - b).length() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn a_quarter_turn_keeps_the_length_and_the_bottom() {
        let o = standing(90.);
        let radius = 2. / FRAC_PI_2;
        near(o.place(DVec3::ZERO), DVec3::ZERO);
        near(o.place(DVec3::new(0.5, 0., 0.3)), DVec3::new(0.5, 0., 0.3));
        near(o.place(DVec3::Y * 2.), DVec3::new(radius, radius, 0.));
        // Points one step apart up the middle stay that far apart round
        // the arc.
        let step = o.place(DVec3::Y * 0.4).distance(o.place(DVec3::Y * 0.6));
        assert!((step - 2. * radius * (0.1 / radius).sin()).abs() < 1e-9);
    }

    #[test]
    fn direction_turns_the_lean() {
        let mut o = standing(90.);
        o.direction = 90.;
        let top = o.place(DVec3::Y * 2.);
        assert!(top.x.abs() < 1e-9 && top.z < -1., "{top}");
        o.direction = 180.;
        assert!(o.place(DVec3::Y * 2.).x < -1.);
        o.direction = 0.;
        o.strength = -90.;
        assert!(o.place(DVec3::Y * 2.).x < -1.);
    }

    #[test]
    fn modes_differ_only_outside_the_box() {
        let above = DVec3::Y * 3.;
        let below = DVec3::new(0.2, -1., 0.);
        let mut o = standing(90.);
        let radius = 2. / FRAC_PI_2;
        // Limited: straight on past the top; the part below stays.
        near(o.place(above), DVec3::new(radius + 1., radius, 0.));
        near(o.place(below), below);
        o.mode = BendMode::WithinBox;
        near(o.place(above), above);
        near(o.place(DVec3::new(0.6, 1., 0.)), DVec3::new(0.6, 1., 0.));
        o.mode = BendMode::Unlimited;
        let (sin, cos) = (3. / radius).sin_cos();
        near(
            o.place(above),
            DVec3::new(radius - radius * cos, radius * sin, 0.),
        );
        assert!(o.place(below).distance(below) > 0.1);
        // In the box all three agree.
        for p in [DVec3::new(0.5, 2., -0.5), DVec3::new(-0.3, 0.7, 0.1)] {
            let all = [BendMode::Limited, BendMode::WithinBox, BendMode::Unlimited]
                .map(|mode| BendBoxOptions { mode, ..o.clone() }.place(p));
            near(all[0], all[1]);
            near(all[0], all[2]);
        }
    }

    #[test]
    fn origins_hold_their_own_part_still() {
        let mut o = standing(180.);
        o.origin = BendOrigin::Top;
        near(o.place(DVec3::Y * 2.), DVec3::Y * 2.);
        near(o.place(DVec3::ZERO), DVec3::new(4. / PI, 2., 0.));
        o.origin = BendOrigin::CenterC;
        near(o.place(DVec3::Y), DVec3::Y);
        let (top, bottom) = (o.place(DVec3::Y * 2.), o.place(DVec3::ZERO));
        assert!(top.x > 0.5);
        near(bottom, DVec3::new(top.x, 2. - top.y, 0.));
        o.origin = BendOrigin::CenterS;
        near(o.place(DVec3::Y), DVec3::Y);
        near(o.place(DVec3::Y * 2.), top);
        near(o.place(DVec3::ZERO), DVec3::new(-top.x, 2. - top.y, 0.));
    }

    #[test]
    fn nothing_moves_without_strength() {
        let p = DVec3::new(0.3, 1.7, -0.2);
        assert_eq!(standing(0.).place(p), p);
        let mut flat = standing(30.);
        flat.area.size.y = 0.;
        assert!(flat.validate().is_err());
        assert!(standing(f64::NAN).validate().is_err());
    }

    use crate::deformers::bend_rings::BendRing;

    fn ring(at: f64, size: f64, twist: f64) -> BendRing {
        BendRing {
            at,
            size,
            twist,
            bend: 1.,
        }
    }

    #[test]
    fn rings_size_and_twist_without_a_bend() {
        let mut o = standing(0.);
        o.rings.list = vec![ring(0., 1., 0.), ring(1., 0.5, 90.)];
        near(o.place(DVec3::X * 0.5), DVec3::X * 0.5);
        // The top is half as wide and a quarter turn round, at its height.
        near(o.place(DVec3::new(0.5, 2., 0.)), DVec3::new(0., 2., -0.25));
        // Past the top the top ring's values hold.
        near(o.place(DVec3::new(0.5, 3., 0.)), DVec3::new(0., 3., -0.25));
        o.mode = BendMode::WithinBox;
        near(o.place(DVec3::new(0.5, 3., 0.)), DVec3::new(0.5, 3., 0.));
        // The middle line itself never moves sideways.
        near(o.place(DVec3::Y * 1.3), DVec3::Y * 1.3);
    }

    #[test]
    fn a_ring_shapes_first_and_then_the_bend_carries_it() {
        let mut o = standing(90.);
        o.rings.list = vec![ring(0., 1., 0.), ring(0.5, 2., 0.), ring(1., 1., 0.)];
        let plain = standing(90.);
        let p = DVec3::new(0.2, 1., -0.3);
        near(o.place(p), plain.place(DVec3::new(0.4, 1., -0.6)));
        near(o.on_curve(0.5, DVec3::ZERO), plain.place(DVec3::Y));
        // The curve leaves straight up and ends level.
        near(o.curve_direction(0.), DVec3::Y);
        near(o.curve_direction(1.), DVec3::X);
        o.origin = BendOrigin::Top;
        near(o.curve_direction(1.), DVec3::Y);
        near(o.curve_direction(0.), DVec3::new(-1., 0., 0.));
    }

    fn with_bends(mut o: BendBoxOptions, bends: &[(f64, f64)]) -> BendBoxOptions {
        let bent = |&(at, bend): &(f64, f64)| BendRing {
            bend,
            ..ring(at, 1., 0.)
        };
        o.rings.list = bends.iter().map(bent).collect();
        o
    }

    #[test]
    fn rings_that_all_bend_by_half_halve_the_strength() {
        let points = [
            DVec3::new(0.4, 1.7, 0.2),
            DVec3::new(-0.3, 0.6, -0.1),
            DVec3::new(0.2, 2.9, 0.),
            DVec3::new(0.2, -0.8, 0.1),
            DVec3::Y,
        ];
        let origins = [
            BendOrigin::Bottom,
            BendOrigin::Top,
            BendOrigin::CenterC,
            BendOrigin::CenterS,
        ];
        for origin in origins {
            for mode in [BendMode::Limited, BendMode::WithinBox, BendMode::Unlimited] {
                let half = BendBoxOptions {
                    origin,
                    mode,
                    direction: 35.,
                    ..standing(80.)
                };
                let whole = BendBoxOptions {
                    strength: 160.,
                    ..half.clone()
                };
                let rings = with_bends(whole, &[(0., 0.5), (0.37, 0.5), (1., 0.5)]);
                for p in points {
                    near(rings.place(p), half.place(p));
                }
            }
        }
    }

    #[test]
    fn a_ring_at_no_bend_keeps_the_part_below_straight() {
        let o = with_bends(standing(120.), &[(0., 0.), (0.37, 0.), (1., 1.)]);
        for p in [DVec3::new(0.5, 0.2, 0.3), DVec3::new(-0.5, 0.74, 0.)] {
            near(o.place(p), p);
        }
        // Above it bends, by less than all of Strength, without a corner.
        near(o.curve_direction(0.37), DVec3::Y);
        let end = o.curve_direction(1.);
        let turn = end.x.atan2(end.y).to_degrees();
        assert!(turn > 20. && turn < 60., "{turn}");
        // The curve keeps its length, and a click finds its place on it.
        let steps: Vec<_> = (0..=1000)
            .map(|i| o.on_curve(i as f64 / 1000., DVec3::ZERO))
            .collect();
        let long: f64 = steps.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!((long - 2.).abs() < 1e-5, "{long}");
        let moved = o
            .started_at(o.place(DVec3::new(0.1, 1.5, 0.)), None)
            .unwrap();
        near(moved.start(), DVec3::Y * 1.5);
        // A new ring takes the bend there already.
        let mut rings = o.rings.clone();
        rings.add(0.2).unwrap();
        assert_eq!(rings.picked().bend, 0.);
        assert!(!with_bends(standing(300.), &[(0., 0.5), (1., 0.5)]).may_fold());
    }

    #[test]
    fn the_current_ring_reaches_to_its_neighbours() {
        let mut o = standing(60.);
        o.rings.add(0.5).unwrap();
        o.rings.add(0.75).unwrap();
        o.rings.current = 1;
        let at = |o: &BendBoxOptions, y: f64| o.reach().at(DVec3::new(0.4, y, 0.));
        assert!((at(&o, 1.) - 1.).abs() < 1e-9);
        for y in [-1., 0., 1.5, 1.7, 2., 3.] {
            assert!(at(&o, y).abs() < 1e-9, "{y}: {}", at(&o, y));
        }
        // Rising all the way to the ring, falling after it.
        let up = [0., 0.25, 0.5, 0.75, 1.].map(|y| at(&o, y));
        assert!(up.windows(2).all(|w| w[0] < w[1]), "{up:?}");
        let down = [1., 1.1, 1.25, 1.4, 1.5].map(|y| at(&o, y));
        assert!(down.windows(2).all(|w| w[0] > w[1]), "{down:?}");
        // The far end's ring carries on past it; the start's doesn't.
        o.rings.current = 3;
        assert_eq!(at(&o, 3.), 1.);
        o.rings.current = 0;
        assert_eq!((at(&o, 0.), at(&o, -0.1)), (1., 0.));
        o.mode = BendMode::Unlimited;
        assert_eq!(at(&o, -0.1), 1.);
        o.mode = BendMode::WithinBox;
        assert_eq!(at(&o, -0.1), 0.);
        // Neither the bend nor the rings' values count.
        let mut other = o.clone();
        (other.strength, other.rings.list[1].size) = (10., 3.);
        assert_eq!(other.for_reach(), o.for_reach());
    }

    #[test]
    fn past_the_start_nothing_changes_whatever_its_ring_does() {
        for strength in [0., 70.] {
            let mut o = standing(strength);
            for ring in &mut o.rings.list {
                (ring.size, ring.twist) = (0.4, 30.);
            }
            let below = DVec3::new(0.5, -0.1, 0.3);
            let level = DVec3::new(0.5, 0., 0.);
            near(o.place(below), below);
            assert!((o.place(level).length() - 0.2).abs() < 1e-9);
            // Past the far end it follows, as wide as the ring there.
            let wide = o.place(DVec3::new(0.5, 3., 0.)) - o.place(DVec3::Y * 3.);
            assert!((wide.length() - 0.2).abs() < 1e-9);
            o.origin = BendOrigin::Top;
            let above = DVec3::new(0.5, 2.1, 0.3);
            near(o.place(above), above);
            assert!((o.place(below) - below).length() > 0.1);
            // Unlimited has no such end.
            o.mode = BendMode::Unlimited;
            assert!((o.place(above) - above).length() > 0.1);
        }
    }

    #[test]
    fn a_click_moves_the_start_and_keeps_the_far_end() {
        for strength in [0., 70., -200., 300.] {
            let mut o = standing(strength);
            o.direction = 25.;
            o.rings.list[1].size = 0.7;
            o.rings.list[1].twist = 40.;
            // A point near the middle line, 0.5 m up before the bend. Not on
            // the side: 300 degrees folds the box there, and a point where
            // two parts of the mesh meet has no one height.
            let p = o.place(DVec3::new(0.2, 0.5, 0.1));
            let moved = o.started_at(p, None).unwrap();
            near(moved.start(), DVec3::Y * 0.5);
            near(moved.area.end(true), DVec3::Y * 2.);
            assert_eq!((moved.strength, &moved.rings), (strength, &o.rings));
            // Below the box it grows to there.
            let lower = o.started_at(DVec3::new(0.1, -3., 0.), None).unwrap();
            near(lower.start(), DVec3::Y * -3.);
            // At or past the far end there is nothing left to bend.
            assert!(
                o.started_at(o.place(DVec3::new(0.1, 2., 0.)), None)
                    .is_err()
            );
        }
        let mut o = standing(50.);
        o.origin = BendOrigin::Top;
        let p = o.place(DVec3::new(0.3, 1.5, 0.));
        let moved = o.started_at(p, None).unwrap();
        near(moved.start(), DVec3::Y * 1.5);
        near(moved.area.end(false), DVec3::ZERO);
        o.origin = BendOrigin::CenterC;
        let p = o.place(DVec3::new(0.3, 1.5, 0.));
        let moved = o.started_at(p, None).unwrap();
        near(moved.area.center, DVec3::Y * 1.5);
        assert_eq!(moved.area.size, o.area.size);
    }

    #[test]
    fn a_tight_bend_or_a_wide_ring_may_fold() {
        // 1 m wide and 2 m long: the inside runs out at 4 radians.
        assert!(!standing(0.).may_fold());
        assert!(!standing(228.).may_fold());
        assert!(standing(231.).may_fold() && standing(-231.).may_fold());
        let mut o = standing(150.);
        o.rings.list.insert(1, ring(0.5, 1.6, 0.));
        assert!(o.may_fold());
        o.origin = BendOrigin::CenterS;
        assert!(o.may_fold());
        o.rings.list[1].size = 0.5;
        assert!(!o.may_fold());
    }
}
