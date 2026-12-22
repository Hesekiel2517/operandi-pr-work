//! More point operators for the test build (Particles & Replicator concept,
//! steps 5 and 6, provisional): users try them, then the maintainer decides
//! which stay. Each writes one part of the point stream (point_set.rs) and,
//! like Point Transform and Point Shade (point_op.rs), is shaped by a
//! falloff and a Strength and keeps no state between frames.
//!
//! - **Point Attribute** sets, adds to, multiplies or randomizes a number
//!   attribute by name (`weight`, `age`, `time_scale`, your own).
//! - **Point Variant** picks the variant each point instances: at random
//!   from the Seed, by the falloff's weight, by an attribute, or in turn.
//!   Adding it from an Instancer's Operators stack switches the
//!   Instancer's Variant Pick to Point Map, so the pick takes effect.
//! - **Point Time** shifts each copy's animation (`time_offset`, seconds)
//!   and changes its speed (`time_scale`), by fixed and random amounts.
//! - **Point Filter** hides points (`visible` 0) by the falloff's weight, a
//!   share at random, or an attribute's range; Invert keeps the others.
//! - **Point Align** turns each point so one of its axes points at an item,
//!   along a direction, along its velocity, or away from the stream's
//!   centre.
//! - **Point Expression** writes an attribute from an expression in the
//!   language of the simulation rules (`@age * 2`, `if(@y > 1, 1, 0)`,
//!   `near(Sphere)`), so one formula works on particles and on copies. It
//!   needs the physics feature (the default build has it); without it the
//!   points pass through unchanged. `around()` reads 0 here (only the
//!   simulation keeps neighbours).
use super::point_set::{PointSet, attr};
use super::replicator::{random, signed};
use crate::{Result, Scene};
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

const CHANNEL_ATTRIBUTE: u64 = 120;
const CHANNEL_VARIANT: u64 = 121;
const CHANNEL_TIME: u64 = 122;
const CHANNEL_FILTER: u64 = 124;
#[cfg_attr(not(feature = "physics"), allow(dead_code))]
const CHANNEL_EXPRESSION: u64 = 125;

// ---------------------------------------------------------- Attribute

/// What a Point Attribute does to its attribute.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttributeMode {
    /// Value, blended in by the weight.
    #[default]
    Set,
    /// Adds Value × weight.
    Add,
    /// Multiplies by Value, blended in by the weight.
    Multiply,
    /// A random number from Low to High, blended in by the weight.
    Random,
    /// The weight itself (Strength × falloff), times Value.
    Weight,
}

impl AttributeMode {
    pub const ALL: [AttributeMode; 5] = [
        AttributeMode::Set,
        AttributeMode::Add,
        AttributeMode::Multiply,
        AttributeMode::Random,
        AttributeMode::Weight,
    ];
    pub fn label(self) -> &'static str {
        match self {
            AttributeMode::Set => "Set",
            AttributeMode::Add => "Add",
            AttributeMode::Multiply => "Multiply",
            AttributeMode::Random => "Random",
            AttributeMode::Weight => "Weight",
        }
    }
}

/// Point Attribute's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AttributeOp {
    /// The number attribute written; made when missing.
    pub name: String,
    pub mode: AttributeMode,
    pub value: f64,
    pub low: f64,
    pub high: f64,
}

impl Default for AttributeOp {
    fn default() -> Self {
        Self {
            name: "weight".into(),
            mode: AttributeMode::Set,
            value: 1.,
            low: 0.,
            high: 1.,
        }
    }
}

pub(crate) fn attribute(set: &mut PointSet, a: &AttributeOp, seed: u32, weights: &[f64]) {
    let fill = if a.mode == AttributeMode::Multiply {
        1.
    } else {
        0.
    };
    for (i, &w) in weights.iter().enumerate() {
        let old = set.number(&a.name, i).unwrap_or(fill);
        let new = match a.mode {
            AttributeMode::Set => old + (a.value - old) * w,
            AttributeMode::Add => old + a.value * w,
            AttributeMode::Multiply => old * (1. + (a.value - 1.) * w),
            AttributeMode::Random => {
                let r = random(seed, set.ids[i] as usize, CHANNEL_ATTRIBUTE);
                old + (a.low + (a.high - a.low) * r - old) * w
            }
            AttributeMode::Weight => a.value * w,
        };
        set.set_number(&a.name, i, new, fill);
    }
}

// ---------------------------------------------------------- Variant

/// How a Point Variant picks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VariantBy {
    /// At random from the Seed and the point's id.
    #[default]
    Random,
    /// The falloff's weight: 0 the first variant, 1 the last.
    Falloff,
    /// A number attribute from Low (first variant) to High (last).
    Attribute,
    /// In turn by point id.
    Sequence,
}

impl VariantBy {
    pub const ALL: [VariantBy; 4] = [
        VariantBy::Random,
        VariantBy::Falloff,
        VariantBy::Attribute,
        VariantBy::Sequence,
    ];
    pub fn label(self) -> &'static str {
        match self {
            VariantBy::Random => "Random",
            VariantBy::Falloff => "Falloff",
            VariantBy::Attribute => "Attribute",
            VariantBy::Sequence => "Sequence",
        }
    }
}

/// Point Variant's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VariantOp {
    pub by: VariantBy,
    /// How many variants to pick among (the Instancer's, in order).
    pub count: u32,
    /// First variant picked (0 the Instancer's first).
    pub first: u32,
    pub attribute: String,
    pub low: f64,
    pub high: f64,
}

impl Default for VariantOp {
    fn default() -> Self {
        Self {
            by: VariantBy::Random,
            count: 2,
            first: 0,
            attribute: attr::AGE.into(),
            low: 0.,
            high: 1.,
        }
    }
}

pub(crate) fn variant(
    set: &mut PointSet,
    v: &VariantOp,
    seed: u32,
    weights: &[f64],
    falloff: Option<&[f64]>,
) {
    let n = f64::from(v.count.max(1));
    let span = v.high - v.low;
    for (i, &w) in weights.iter().enumerate() {
        let id = set.ids[i];
        // A point the falloff leaves out keeps its variant; Strength is a
        // share of points that change, drawn per point.
        let chance = if v.by == VariantBy::Falloff {
            w.min(1.).max(0.)
        } else {
            w
        };
        if chance <= 0. || (chance < 1. && random(seed, id as usize, CHANNEL_VARIANT + 1) >= chance)
        {
            continue;
        }
        let t = match v.by {
            VariantBy::Random => random(seed, id as usize, CHANNEL_VARIANT),
            VariantBy::Falloff => falloff.map_or(1., |f| f[i]),
            VariantBy::Attribute => {
                let x = set.number(&v.attribute, i).unwrap_or(v.low);
                if span.abs() > f64::EPSILON {
                    (x - v.low) / span
                } else {
                    0.
                }
            }
            VariantBy::Sequence => {
                let k = (id % u64::from(v.count.max(1))) as f64;
                (k + 0.5) / n
            }
        };
        let pick = (t.clamp(0., 1.) * n).floor().min(n - 1.);
        set.set_number(attr::VARIANT, i, f64::from(v.first) + pick, 0.);
    }
}

// ---------------------------------------------------------- Time

/// Point Time's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimeOp {
    /// Seconds later each copy's animation starts (negative: earlier).
    pub offset: f64,
    /// Up to this many seconds more, per point at random (±).
    pub random_offset: f64,
    /// Percent speed (100: unchanged).
    pub speed: f64,
    /// ± percent speed per point at random.
    pub random_speed: f64,
}

impl Default for TimeOp {
    fn default() -> Self {
        Self {
            offset: 0.,
            random_offset: 1.,
            speed: 100.,
            random_speed: 0.,
        }
    }
}

pub(crate) fn time(set: &mut PointSet, t: &TimeOp, seed: u32, weights: &[f64]) {
    for (i, &w) in weights.iter().enumerate() {
        if w == 0. {
            continue;
        }
        let k = set.ids[i] as usize;
        let shift = t.offset + signed(seed, k, CHANNEL_TIME) * t.random_offset;
        let old = set.number(attr::TIME_OFFSET, i).unwrap_or(0.);
        set.set_number(attr::TIME_OFFSET, i, old + shift * w, 0.);
        let speed = (t.speed + signed(seed, k, CHANNEL_TIME + 1) * t.random_speed) / 100.;
        let old = set.number(attr::TIME_SCALE, i).unwrap_or(1.);
        set.set_number(attr::TIME_SCALE, i, old * (1. + (speed - 1.) * w), 1.);
    }
}

// ---------------------------------------------------------- Filter

/// What a Point Filter reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterBy {
    /// Hides points whose weight is below Threshold.
    #[default]
    Falloff,
    /// Hides a share of points at random: (100 − Keep) percent × weight.
    Random,
    /// Hides points whose attribute lies outside Low to High.
    Attribute,
}

impl FilterBy {
    pub const ALL: [FilterBy; 3] = [FilterBy::Falloff, FilterBy::Random, FilterBy::Attribute];
    pub fn label(self) -> &'static str {
        match self {
            FilterBy::Falloff => "Falloff",
            FilterBy::Random => "Random",
            FilterBy::Attribute => "Attribute",
        }
    }
}

/// Point Filter's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FilterOp {
    pub by: FilterBy,
    /// Falloff: the weight a point needs to stay, 0–1.
    pub threshold: f64,
    /// Random: percent of points kept at full weight.
    pub keep: f64,
    pub attribute: String,
    pub low: f64,
    pub high: f64,
    /// Hides the points that would stay, and keeps the others.
    pub invert: bool,
}

impl Default for FilterOp {
    fn default() -> Self {
        Self {
            by: FilterBy::Falloff,
            threshold: 0.5,
            keep: 50.,
            attribute: attr::AGE.into(),
            low: 0.,
            high: 1.,
            invert: false,
        }
    }
}

pub(crate) fn filter(set: &mut PointSet, f: &FilterOp, seed: u32, weights: &[f64]) {
    for (i, &w) in weights.iter().enumerate() {
        let stays = match f.by {
            FilterBy::Falloff => w >= f.threshold,
            FilterBy::Random => {
                let drop = (1. - f.keep / 100.).clamp(0., 1.) * w;
                random(seed, set.ids[i] as usize, CHANNEL_FILTER) >= drop
            }
            FilterBy::Attribute => {
                let x = set.number(&f.attribute, i);
                w <= 0. || x.is_some_and(|x| (f.low..=f.high).contains(&x))
            }
        };
        if stays == f.invert {
            set.set_number(attr::VISIBLE, i, 0., 1.);
        }
    }
}

// ---------------------------------------------------------- Align

/// What a Point Align turns the points towards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlignTo {
    /// The Target item's world position.
    #[default]
    Item,
    /// Direction, in the points' space.
    Direction,
    /// Each point's velocity (points without one keep their turn).
    Velocity,
    /// Away from the centre of all the points.
    Outward,
}

impl AlignTo {
    pub const ALL: [AlignTo; 4] = [
        AlignTo::Item,
        AlignTo::Direction,
        AlignTo::Velocity,
        AlignTo::Outward,
    ];
    pub fn label(self) -> &'static str {
        match self {
            AlignTo::Item => "Item",
            AlignTo::Direction => "Direction",
            AlignTo::Velocity => "Velocity",
            AlignTo::Outward => "Outward",
        }
    }
}

/// Point Align's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AlignOp {
    pub to: AlignTo,
    /// The item aimed at (0: none; points keep their turn).
    pub target: u64,
    pub direction: DVec3,
    /// The point's own axis that is aimed: 0 X, 1 Y, 2 Z.
    pub axis: u8,
    /// Keeps the second axis close to this up direction (points' space).
    pub up: DVec3,
}

impl Default for AlignOp {
    fn default() -> Self {
        Self {
            to: AlignTo::Item,
            target: 0,
            direction: DVec3::Y,
            axis: 2,
            up: DVec3::Y,
        }
    }
}

/// The rotation that turns `axis` (0 X, 1 Y, 2 Z) towards `dir`, keeping
/// the next axis as close to `up` as it can.
fn aim(axis: u8, dir: DVec3, up: DVec3) -> Option<DQuat> {
    let f = dir.try_normalize()?;
    let up = up.try_normalize().unwrap_or(DVec3::Y);
    let side = up
        .cross(f)
        .try_normalize()
        .or_else(|| DVec3::X.cross(f).try_normalize())?;
    let up = f.cross(side);
    // Columns of the turned frame: (side, up, f) aims Z; rotate the
    // assignment for X and Y.
    let m = match axis {
        0 => glam::DMat3::from_cols(f, side, up),
        1 => glam::DMat3::from_cols(up, f, side),
        _ => glam::DMat3::from_cols(side, up, f),
    };
    Some(DQuat::from_mat3(&m).normalize())
}

pub(crate) fn align(scene: &Scene, set: &mut PointSet, a: &AlignOp, weights: &[f64]) {
    let to_local = set.world.inverse();
    let target = match a.to {
        AlignTo::Item => {
            let Ok(m) = scene.world_matrix(a.target) else {
                return;
            };
            Some(to_local.transform_point3(m.w_axis.truncate()))
        }
        AlignTo::Outward => {
            let n = set.len().max(1) as f64;
            Some(set.positions.iter().copied().sum::<DVec3>() / n)
        }
        _ => None,
    };
    for (i, &w) in weights.iter().enumerate() {
        if w <= 0. {
            continue;
        }
        let p = set.positions[i];
        let dir = match a.to {
            AlignTo::Item => target.map_or(DVec3::ZERO, |t| t - p),
            AlignTo::Outward => target.map_or(DVec3::ZERO, |c| p - c),
            AlignTo::Direction => a.direction,
            AlignTo::Velocity => set.velocity(i),
        };
        let Some(turn) = aim(a.axis, dir, a.up) else {
            continue;
        };
        set.orientations[i] = set.orientations[i].slerp(turn, w.min(1.)).normalize();
    }
}

// ---------------------------------------------------------- Expression

/// Point Expression's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExpressionOp {
    /// The attribute written. `x`, `y`, `z` move the point (its own
    /// space); `scale` scales it evenly; any other name is a number
    /// attribute.
    pub attribute: String,
    /// The expression (simulation rule language, provisional).
    pub text: String,
}

impl Default for ExpressionOp {
    fn default() -> Self {
        Self {
            attribute: "weight".into(),
            text: "@y".into(),
        }
    }
}

impl ExpressionOp {
    /// Why the text can't run, if it can't.
    pub fn problem(&self) -> Option<String> {
        if self.attribute.trim().is_empty() {
            return Some("Name the attribute it writes".into());
        }
        expression_problem(&self.text)
    }
}

#[cfg(feature = "physics")]
fn expression_problem(text: &str) -> Option<String> {
    operandi_physics::expr::parse(text)
        .err()
        .map(|e| e.to_string())
}

#[cfg(not(feature = "physics"))]
fn expression_problem(_text: &str) -> Option<String> {
    Some("This build of Operandi has no expressions (physics feature off)".into())
}

#[cfg(feature = "physics")]
pub(crate) fn expression(
    scene: &Scene,
    set: &mut PointSet,
    e: &ExpressionOp,
    seed: u32,
    weights: &[f64],
) {
    use operandi_physics::expr::{self, Global};
    let Ok(parsed) = expr::parse(&e.text) else {
        return;
    };
    let items: Vec<Option<DVec3>> = parsed
        .points
        .iter()
        .map(|name| {
            let item = scene.items.iter().find(|i| &i.name == name)?;
            scene
                .world_matrix(item.id)
                .ok()
                .map(|m| m.w_axis.truncate())
        })
        .collect();
    let time = &scene.time;
    let frame = time.current_frame() as f32;
    let seconds = time.current.seconds() as f32;
    let dt = time.rate.frame_duration().seconds() as f32;

    struct Point<'a> {
        set: &'a PointSet,
        names: &'a [String],
        items: &'a [Option<DVec3>],
        i: usize,
        world: DVec3,
        globals: [f32; 3],
        rand: f32,
    }
    impl expr::Scope for Point<'_> {
        fn own(&self, k: usize) -> f32 {
            let v = self.set.velocity(self.i);
            (match k {
                0 => self.world.x,
                1 => self.world.y,
                2 => self.world.z,
                3 => v.x,
                4 => v.y,
                5 => v.z,
                6 => v.length(),
                7 => self.set.number(attr::AGE, self.i).unwrap_or(0.),
                _ => self.set.ids[self.i] as f64,
            }) as f32
        }
        fn value(&self, k: usize) -> f32 {
            self.names
                .get(k)
                .and_then(|n| self.set.number(n, self.i))
                .unwrap_or(0.) as f32
        }
        fn global(&self, g: Global) -> f32 {
            match g {
                Global::Frame => self.globals[0],
                Global::Time => self.globals[1],
                Global::Dt => self.globals[2],
                Global::Pi => std::f32::consts::PI,
            }
        }
        fn near(&self, k: usize) -> f32 {
            self.items
                .get(k)
                .copied()
                .flatten()
                .map_or(0., |p| p.distance(self.world)) as f32
        }
        fn pos(&self, k: usize, axis: usize) -> f32 {
            self.items
                .get(k)
                .copied()
                .flatten()
                .map_or(0., |p| p[axis.min(2)]) as f32
        }
        fn around(&self, _k: usize) -> f32 {
            0.
        }
        fn rand(&self) -> f32 {
            self.rand
        }
    }

    let values: Vec<f64> = (0..set.len())
        .map(|i| {
            let world = set.world.transform_point3(set.positions[i]);
            let scope = Point {
                set,
                names: &parsed.values,
                items: &items,
                i,
                world,
                globals: [frame, seconds, dt],
                rand: random(seed, set.ids[i] as usize, CHANNEL_EXPRESSION) as f32,
            };
            f64::from(expr::eval(&parsed.expr, &scope))
        })
        .collect();
    for (i, (&w, &x)) in weights.iter().zip(&values).enumerate() {
        if w == 0. {
            continue;
        }
        match e.attribute.as_str() {
            "x" | "y" | "z" => {
                let axis = usize::from(e.attribute.as_bytes()[0] - b'x');
                let old = set.positions[i][axis];
                set.positions[i][axis] = old + (x - old) * w;
            }
            "scale" => {
                let old = set.scales[i];
                set.scales[i] = old + (DVec3::splat(x) - old) * w;
            }
            name => {
                let old = set.number(name, i).unwrap_or(0.);
                set.set_number(name, i, old + (x - old) * w, 0.);
            }
        }
    }
}

#[cfg(not(feature = "physics"))]
pub(crate) fn expression(_: &Scene, _: &mut PointSet, _: &ExpressionOp, _: u32, _: &[f64]) {}

/// Checks the settings that can't be any value.
pub(crate) fn validate_finite(values: &[f64], what: &str) -> Result<()> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(format!("{what} settings must be finite").into())
    }
}
