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
use crate::deformers::deform_box::DeformBox;
use crate::{Mesh, Result};
use glam::{DMat4, DVec3};
use std::collections::BTreeSet;

/// Less bend than this (radians) changes nothing.
const NO_BEND: f64 = 1e-12;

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
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct BendBoxOptions {
    pub area: DeformBox,
    /// Degrees the box turns from end to end.
    pub strength: f64,
    /// Degrees round the box's Axis: the way the bend leans.
    pub direction: f64,
    pub mode: BendMode,
    pub origin: BendOrigin,
}

impl BendBoxOptions {
    pub fn validate(&self) -> Result<()> {
        if !(self.strength.is_finite() && self.direction.is_finite()) {
            return Err("Bend++ values must be finite".into());
        }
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

    /// Where world point `p` goes.
    pub fn place(&self, p: DVec3) -> DVec3 {
        let turn = self.strength.to_radians();
        if turn.abs() < NO_BEND || (self.mode == BendMode::WithinBox && !self.area.contains(p)) {
            return p;
        }
        self.curl(p, turn)
    }

    /// [`Self::place`] without the box test, so the box's own outline and
    /// the handles bend whatever the Mode.
    pub fn place_on_box(&self, p: DVec3) -> DVec3 {
        let turn = self.strength.to_radians();
        if turn.abs() < NO_BEND {
            return p;
        }
        self.curl(p, turn)
    }

    fn curl(&self, p: DVec3, turn: f64) -> DVec3 {
        let up = self.area.along();
        let lean = self.area.direction(self.direction);
        let start = self.start();
        let from = p - start;
        let (height, side) = (from.dot(up), from.dot(lean));
        let across = from - up * height - lean * side;
        let length = self.area.length();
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
                .map(|mode| BendBoxOptions { mode, ..o }.place(p));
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
}
