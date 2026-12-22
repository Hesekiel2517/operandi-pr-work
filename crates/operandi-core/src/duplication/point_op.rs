//! Point operators (Particles & Replicator concept, step 3, provisional):
//! items between a point source and an Instancer that change the points
//! of the stream (point_set.rs) by name, each shaped by an optional
//! falloff and a Strength, as Modo's Particle Basic Modifier sits on the
//! wire between a generator and a Replicator.
//!
//! - **Point Transform** moves, turns and scales points, by fixed amounts
//!   and by random ones from its Seed and each point's id.
//! - **Point Shade** writes the `color` attribute from a two-colour
//!   gradient, read by the point's random number, the falloff, or another
//!   attribute.
//!
//! An operator keeps no state between frames and reads only its input,
//! so frame N never needs frame N−1. Its falloff is read in world space
//! at each point (the falloff item's own transform places it). With no
//! falloff every point gets the full Strength. Turning it off (Enable)
//! passes the points through unchanged.
//!
//! The Instancer's Operators stack (Properties) lists the chain upstream
//! of an Instancer and adds, removes and reorders operators there; each
//! is one undo step. Native version 182.
use super::point_op_extra::{
    AlignOp, AttributeOp, ExpressionOp, FilterOp, TimeOp, VariantOp, validate_finite,
};
use super::point_set::{PointSet, attr};
use crate::{Result, Scene};
use glam::{DMat4, DQuat, DVec3, EulerRot};
use serde::{Deserialize, Serialize};

/// A new Point Transform's name.
pub const TRANSFORM_NAME: &str = "Point Transform";
/// A new Point Shade's name.
pub const SHADE_NAME: &str = "Point Shade";
/// Random channels an operator draws from its Seed (apart from the
/// Instancer's 0..12, so the same Seed gives unrelated values).
const CHANNEL_POSITION: u64 = 101;
const CHANNEL_ROTATION: u64 = 104;
const CHANNEL_SCALE: u64 = 107;
const CHANNEL_SHADE: u64 = 110;

/// One point operator's settings, shown in Properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PointOp {
    /// The item whose points come in: a mesh, a generator or another
    /// operator (0: none yet).
    pub input: u64,
    /// Off: points pass through unchanged.
    pub enabled: bool,
    /// Percent of the effect at full falloff weight.
    pub strength: f64,
    /// A falloff item shaping the effect (0: none, full everywhere).
    pub falloff: u64,
    /// Drives the operator's random values.
    pub seed: u32,
    pub kind: OpKind,
}

impl Default for PointOp {
    fn default() -> Self {
        Self::of(OpKind::Transform(TransformOp::default()))
    }
}

/// What a point operator does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpKind {
    Transform(TransformOp),
    Shade(ShadeOp),
    // Test build (point_op_extra.rs): kept or dropped after users try them.
    Attribute(AttributeOp),
    Variant(VariantOp),
    Time(TimeOp),
    Filter(FilterOp),
    Align(AlignOp),
    Expression(ExpressionOp),
}

impl OpKind {
    /// The item type's name, which is also a new item's name.
    pub fn name(&self) -> &'static str {
        match self {
            OpKind::Transform(_) => TRANSFORM_NAME,
            OpKind::Shade(_) => SHADE_NAME,
            OpKind::Attribute(_) => "Point Attribute",
            OpKind::Variant(_) => "Point Variant",
            OpKind::Time(_) => "Point Time",
            OpKind::Filter(_) => "Point Filter",
            OpKind::Align(_) => "Point Align",
            OpKind::Expression(_) => "Point Expression",
        }
    }

    /// Every kind's word for `parse`, in menu order.
    pub const WORDS: [&'static str; 8] = [
        "transform",
        "shade",
        "attribute",
        "variant",
        "time",
        "filter",
        "align",
        "expression",
    ];

    /// A new operator of the kind called `word` (`transform`, `shade`).
    pub fn parse(word: &str) -> Option<OpKind> {
        match word {
            "transform" => Some(OpKind::Transform(TransformOp::default())),
            "shade" => Some(OpKind::Shade(ShadeOp::default())),
            "attribute" => Some(OpKind::Attribute(AttributeOp::default())),
            "variant" => Some(OpKind::Variant(VariantOp::default())),
            "time" => Some(OpKind::Time(TimeOp::default())),
            "filter" => Some(OpKind::Filter(FilterOp::default())),
            "align" => Some(OpKind::Align(AlignOp::default())),
            "expression" => Some(OpKind::Expression(ExpressionOp::default())),
            _ => None,
        }
    }

    fn same_kind(&self, other: &OpKind) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// Point Transform's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TransformOp {
    /// Metres per axis, in the points' space.
    pub position: DVec3,
    /// Degrees per axis, about each point's own axes.
    pub rotation: DVec3,
    /// Percent per axis (100: unchanged).
    pub scale: DVec3,
    /// ± metres per axis.
    pub random_position: DVec3,
    /// ± degrees per axis.
    pub random_rotation: DVec3,
    /// ± percent per axis.
    pub random_scale: DVec3,
    /// Random Scale uses its X for all three axes.
    pub uniform_scale: bool,
}

impl Default for TransformOp {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            rotation: DVec3::ZERO,
            scale: DVec3::splat(100.),
            random_position: DVec3::ZERO,
            random_rotation: DVec3::ZERO,
            random_scale: DVec3::ZERO,
            uniform_scale: true,
        }
    }
}

/// What a Point Shade reads to pick a place on its gradient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShadeBy {
    /// The point's random number (Seed and id).
    #[default]
    Random,
    /// The falloff's weight at the point.
    Falloff,
    /// A number attribute, from Low (start colour) to High (end colour).
    Attribute,
}

impl ShadeBy {
    pub const ALL: [ShadeBy; 3] = [ShadeBy::Random, ShadeBy::Falloff, ShadeBy::Attribute];
    pub fn label(self) -> &'static str {
        match self {
            ShadeBy::Random => "Random",
            ShadeBy::Falloff => "Falloff",
            ShadeBy::Attribute => "Attribute",
        }
    }
}

/// Point Shade's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShadeOp {
    pub by: ShadeBy,
    /// Linear RGB at the gradient's start.
    pub start: DVec3,
    /// Linear RGB at the gradient's end.
    pub end: DVec3,
    /// The attribute read by [`ShadeBy::Attribute`].
    pub attribute: String,
    pub low: f64,
    pub high: f64,
}

impl Default for ShadeOp {
    fn default() -> Self {
        Self {
            by: ShadeBy::Random,
            start: DVec3::new(0.8, 0.8, 0.8),
            end: DVec3::new(0.8, 0.2, 0.1),
            attribute: attr::AGE.into(),
            low: 0.,
            high: 1.,
        }
    }
}

impl PointOp {
    /// A new operator doing `kind`, the other settings at their defaults.
    pub fn of(kind: OpKind) -> Self {
        Self {
            input: 0,
            enabled: true,
            strength: 100.,
            falloff: 0,
            seed: 401,
            kind,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !self.strength.is_finite() {
            return Err("Strength must be a finite number".into());
        }
        match &self.kind {
            OpKind::Transform(t) => {
                let all = [
                    t.position,
                    t.rotation,
                    t.scale,
                    t.random_position,
                    t.random_rotation,
                    t.random_scale,
                ];
                if !all.iter().all(|v| v.is_finite()) {
                    return Err("Point Transform settings must be finite".into());
                }
            }
            OpKind::Shade(s) => {
                if !(s.start.is_finite() && s.end.is_finite() && s.low.is_finite())
                    || !s.high.is_finite()
                {
                    return Err("Point Shade settings must be finite".into());
                }
            }
            OpKind::Attribute(a) => {
                validate_finite(&[a.value, a.low, a.high], "Point Attribute")?;
                if a.name.trim().is_empty() {
                    return Err("Name the attribute Point Attribute writes".into());
                }
            }
            OpKind::Variant(v) => validate_finite(&[v.low, v.high], "Point Variant")?,
            OpKind::Time(t) => validate_finite(
                &[t.offset, t.random_offset, t.speed, t.random_speed],
                "Point Time",
            )?,
            OpKind::Filter(f) => {
                validate_finite(&[f.threshold, f.keep, f.low, f.high], "Point Filter")?
            }
            OpKind::Align(a) => {
                if !(a.direction.is_finite() && a.up.is_finite()) || a.axis > 2 {
                    return Err("Point Align settings must be finite, axis 0-2".into());
                }
            }
            OpKind::Expression(e) => {
                if e.attribute.trim().is_empty() {
                    return Err("Name the attribute Point Expression writes".into());
                }
                if e.text.len() > 2000 {
                    return Err("The expression is too long".into());
                }
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------- evaluation

/// Up to `limit` points of point operator item `id`; `None` when it has no
/// usable input.
pub fn operated(scene: &Scene, id: u64, limit: usize) -> Option<PointSet> {
    let op = scene.item(id)?.point_op.as_deref()?;
    if !super::push_apart::can_feed(scene, id, op.input) {
        return None;
    }
    let mut set = super::point_set::of_item(scene, op.input, limit)?;
    if !op.enabled || set.is_empty() {
        return Some(set);
    }
    let falloff = falloff_weights(scene, id, op.falloff, &set);
    let weights = weights(op, falloff.as_deref(), set.len());
    use super::point_op_extra as extra;
    let seed = op.seed;
    match &op.kind {
        OpKind::Transform(t) => transform(&mut set, t, seed, &weights),
        OpKind::Shade(s) => shade(&mut set, s, seed, &weights),
        OpKind::Attribute(a) => extra::attribute(&mut set, a, seed, &weights),
        OpKind::Variant(v) => extra::variant(&mut set, v, seed, &weights, falloff.as_deref()),
        OpKind::Time(t) => extra::time(&mut set, t, seed, &weights),
        OpKind::Filter(f) => extra::filter(&mut set, f, seed, &weights),
        OpKind::Align(a) => extra::align(scene, &mut set, a, &weights),
        OpKind::Expression(e) => extra::expression(scene, &mut set, e, seed, &weights),
    }
    Some(set)
}

/// Each point's weight: Strength × the falloff at its world position (1
/// with no falloff; 0 where a falloff link names a gone item).
fn weights(op: &PointOp, falloff: Option<&[f64]>, n: usize) -> Vec<f64> {
    let strength = op.strength / 100.;
    (0..n)
        .map(|i| strength * falloff.map_or(1., |w| w[i]))
        .collect()
}

/// The falloff's weight at each point, `None` with no falloff linked.
fn falloff_weights(scene: &Scene, id: u64, falloff: u64, set: &PointSet) -> Option<Vec<f64>> {
    if falloff == 0 {
        return None;
    }
    let chain = crate::meshop_tool_chain::resolve(
        scene,
        id,
        &[crate::meshop_tool_chain::ChainLink::new(falloff)],
    );
    let weigh = chain.weigher();
    Some(
        set.positions
            .iter()
            .map(|p| weigh(set.world.transform_point3(*p)).clamp(0., 1.))
            .collect(),
    )
}

fn transform(set: &mut PointSet, t: &TransformOp, seed: u32, weights: &[f64]) {
    use super::replicator::signed;
    for (i, &w) in weights.iter().enumerate() {
        if w == 0. {
            continue;
        }
        let k = set.ids[i] as usize;
        let jitter = |c: u64| {
            DVec3::new(
                signed(seed, k, c),
                signed(seed, k, c + 1),
                signed(seed, k, c + 2),
            )
        };
        let offset = t.position + jitter(CHANNEL_POSITION) * t.random_position;
        set.positions[i] += offset * w;
        let angles = (t.rotation + jitter(CHANNEL_ROTATION) * t.random_rotation) * w;
        if angles != DVec3::ZERO {
            let turn = DQuat::from_euler(
                EulerRot::ZYX,
                angles.z.to_radians(),
                angles.y.to_radians(),
                angles.x.to_radians(),
            );
            set.orientations[i] = (set.orientations[i] * turn).normalize();
        }
        let random = jitter(CHANNEL_SCALE);
        let random = if t.uniform_scale {
            DVec3::splat(random.x * t.random_scale.x)
        } else {
            random * t.random_scale
        };
        let factor = (t.scale + random) / 100.;
        set.scales[i] *= DVec3::ONE + (factor - DVec3::ONE) * w;
    }
}

fn shade(set: &mut PointSet, s: &ShadeOp, seed: u32, weights: &[f64]) {
    let span = s.high - s.low;
    let had = set.attributes.contains_key(attr::COLOR);
    for (i, &w) in weights.iter().enumerate() {
        let t = match s.by {
            ShadeBy::Random => super::replicator::random(seed, set.ids[i] as usize, CHANNEL_SHADE),
            ShadeBy::Falloff => w,
            ShadeBy::Attribute => {
                let v = set.number(&s.attribute, i).unwrap_or(s.low);
                if span.abs() > f64::EPSILON {
                    (v - s.low) / span
                } else {
                    0.
                }
            }
        }
        .clamp(0., 1.);
        let colour = s.start.lerp(s.end, t);
        // Falloff picks the colour by weight, so the whole Strength
        // applies; otherwise the weight blends over the colour already
        // there.
        let blend = if s.by == ShadeBy::Falloff { 1. } else { w };
        let before = set.vector(attr::COLOR, i).filter(|_| had).unwrap_or(colour);
        set.set_vector(attr::COLOR, i, before.lerp(colour, blend), s.start);
    }
}

// ---------------------------------------------------------- chains

impl crate::Item {
    /// The item a point operator (Push Apart or point_op) reads its
    /// points from.
    pub fn points_input(&self) -> Option<u64> {
        self.push_apart
            .as_deref()
            .map(|p| p.input)
            .or_else(|| self.point_op.as_deref().map(|o| o.input))
    }
}

/// The operators upstream of Instancer `rep`, nearest first (Push Aparts
/// and point operators), then the item at the root (a mesh or a
/// generator), when there is one.
pub fn operator_chain(scene: &Scene, rep: u64) -> (Vec<u64>, Option<u64>) {
    let Some(mut at) = scene
        .item(rep)
        .and_then(|i| i.replicator.as_deref())
        .map(|r| r.point_source)
    else {
        return (Vec::new(), None);
    };
    let mut ops = Vec::new();
    for _ in 0..=scene.items.len() {
        let Some(item) = scene.item(at) else {
            return (ops, None);
        };
        match item.points_input() {
            Some(input) if !ops.contains(&at) => {
                ops.push(at);
                at = input;
            }
            Some(_) => return (ops, None),
            None => return (ops, Some(at)),
        }
    }
    (ops, None)
}

/// Whether point operator `op` feeds more than one reader (another
/// operator or Instancer besides the one above it in `rep`'s chain).
pub fn is_shared(scene: &Scene, op: u64) -> bool {
    scene
        .items
        .iter()
        .filter(|i| {
            i.points_input() == Some(op)
                || i.replicator.as_ref().is_some_and(|r| r.point_source == op)
        })
        .count()
        > 1
}

/// Every item that reads `id`'s points directly: operators and Instancers.
pub(crate) fn readers(scene: &Scene, id: u64) -> Vec<u64> {
    scene
        .items
        .iter()
        .filter(|i| {
            i.points_input() == Some(id)
                || i.replicator.as_ref().is_some_and(|r| r.point_source == id)
        })
        .map(|i| i.id)
        .collect()
}

/// Points the reader `reader` (an operator or an Instancer) at `input`.
pub(crate) fn set_reader_input(scene: &mut Scene, reader: u64, input: u64) {
    let Some(item) = scene.item_mut(reader) else {
        return;
    };
    if let Some(r) = item.replicator.as_deref_mut() {
        r.point_source = input;
    } else if let Some(p) = item.push_apart.as_deref_mut() {
        p.input = input;
    } else if let Some(o) = item.point_op.as_deref_mut() {
        o.input = input;
    }
}

// ---------------------------------------------------------- scene

impl Scene {
    /// Add Item > Particles > Point Transform / Point Shade: a new
    /// operator at the end of the item list with no input yet. Returns its
    /// id.
    pub fn add_point_op(&mut self, kind: OpKind) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let name = self.free_name(kind.name());
        let id = self.next_id;
        self.next_id += 1;
        let mut item = super::generator::blank_item(id, name);
        item.point_op = Some(Box::new(PointOp::of(kind)));
        self.items.push(crate::Item::from(item));
        Ok(id)
    }
}

/// A stack row move: towards the Instancer (up) or the source (down).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StackMove {
    Up,
    Down,
}

impl crate::Editor {
    /// A point operator's settings (Properties), one undo step. The kind
    /// can't change: a Point Transform stays one.
    pub(crate) fn set_point_op(&mut self, item: u64, settings: PointOp) -> Result<()> {
        self.require_idle()?;
        settings.validate()?;
        if settings.input != 0 && !super::push_apart::can_feed(&self.scene, item, settings.input) {
            return Err(
                "A point operator's input is a mesh, a generator or another operator, not itself"
                    .into(),
            );
        }
        if settings.falloff != 0
            && !self
                .scene
                .item(settings.falloff)
                .is_some_and(|f| f.is_falloff())
        {
            return Err("That item isn't a falloff".into());
        }
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        let target = scene
            .item_mut(item)
            .filter(|i| i.point_op.is_some())
            .ok_or("That item isn't a point operator")?;
        let current = target.point_op.as_deref().cloned().unwrap_or_default();
        if !current.kind.same_kind(&settings.kind) {
            return Err(format!("A {} stays one", current.kind.name()));
        }
        if current == settings {
            return Ok(());
        }
        let label = format!("{} Settings", settings.kind.name());
        target.point_op = Some(Box::new(settings));
        self.commit_replicator_edit(scene, before, &label)
    }

    /// Operators stack > Add: a new operator of `kind` just below Instancer
    /// `rep` (it reads the Instancer's Point Source, and the Instancer
    /// reads it), in the Instancer's parent. One undo step. Returns its id.
    pub(crate) fn add_instancer_operator(&mut self, rep: u64, kind: OpKind) -> Result<u64> {
        self.require_idle()?;
        let source = self
            .scene
            .item(rep)
            .and_then(|i| i.replicator.as_deref())
            .map(|r| r.point_source)
            .ok_or("That item isn't an Instancer")?;
        if source == 0 {
            return Err("Pick the Instancer's Point Source first".into());
        }
        let label = format!("Add {}", kind.name());
        let kind_is_variant = matches!(kind, OpKind::Variant(_));
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        let id = scene.add_point_op(kind)?;
        let parent = scene.item(rep).and_then(|i| i.parent);
        if let Some(op) = scene.item_mut(id) {
            op.parent = parent;
            if let Some(o) = op.point_op.as_deref_mut() {
                o.input = source;
            }
        }
        set_reader_input(&mut scene, rep, id);
        // A Point Variant only takes effect when the Instancer picks by
        // the stream's `variant`.
        if kind_is_variant
            && let Some(r) = scene
                .item_mut(rep)
                .and_then(|i| i.replicator.as_deref_mut())
        {
            r.pick = super::replicator::VariantPick::PointMap;
        }
        self.commit_replicator_edit(scene, before, &label)?;
        Ok(id)
    }

    /// Operators stack > Remove: takes operator `op` out of every chain
    /// (its readers read its input instead) and deletes it. One undo step.
    pub(crate) fn remove_point_op(&mut self, op: u64) -> Result<()> {
        self.require_idle()?;
        let input = self
            .scene
            .item(op)
            .filter(|i| i.point_op.is_some() || i.push_apart.is_some())
            .and_then(|i| i.points_input())
            .ok_or("That item isn't a point operator")?;
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        for reader in readers(&scene, op) {
            set_reader_input(&mut scene, reader, input);
        }
        scene.items.retain(|i| i.id != op);
        self.commit_replicator_edit(scene, before, "Remove Point Operator")
    }

    /// Operators stack > Move Up / Move Down: swaps operator `op` with its
    /// neighbour in Instancer `rep`'s chain. One undo step; nothing to do
    /// at either end.
    pub(crate) fn move_point_op(&mut self, rep: u64, op: u64, to: StackMove) -> Result<()> {
        self.require_idle()?;
        let (chain, _) = operator_chain(&self.scene, rep);
        let at = chain
            .iter()
            .position(|&o| o == op)
            .ok_or("That operator isn't in the Instancer's stack")?;
        // Nearest first: up is towards the Instancer (index − 1).
        let (upper, lower) = match to {
            StackMove::Up if at > 0 => (chain[at], chain[at - 1]),
            StackMove::Down if at + 1 < chain.len() => (chain[at + 1], chain[at]),
            _ => return Ok(()),
        };
        // `upper` is nearer the source, `lower` nearer the Instancer: after
        // the swap `lower` reads what `upper` read, `upper` reads `lower`,
        // and `lower`'s readers read `upper`.
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        let below = scene
            .item(upper)
            .and_then(|i| i.points_input())
            .unwrap_or(0);
        let above = readers(&scene, lower);
        set_reader_input(&mut scene, lower, below);
        set_reader_input(&mut scene, upper, lower);
        for reader in above {
            set_reader_input(&mut scene, reader, upper);
        }
        self.commit_replicator_edit(scene, before, "Move Point Operator")
    }
}

/// A rotation as XYZ angles in radians (as item rotations), for
/// writing a stream back to Replica Rotation maps.
pub fn rotation_angles(q: DQuat) -> DVec3 {
    crate::Transform::default().angles_for(q)
}

/// The matrix the Instancer reads for point `i` (exposed for tests).
pub fn point_matrix(set: &PointSet, i: usize) -> DMat4 {
    set.world * set.local(i)
}
