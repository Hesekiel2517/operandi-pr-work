//! Follow Animation (core side): a cloth or solid soft body is pulled
//! toward the shape its item's own animation gives it (keys, a skin rig,
//! morphs, Mesh Stack steps) by a damped spring per point, so a figure's
//! flesh moves with the rig and jiggles where its Follow map is weak.
//! The Follow block of a cloth (`ClothSettings::follow`); the solver
//! side is `operandi_physics::FollowDesc`.
//!
//! The item is evaluated once per frame of the solver's range, before
//! its own simulated points are put on it, and every point's place is
//! handed to the solver. The cloth then starts from the evaluated shape
//! at the start frame, not from its base mesh.
//!
//! Scene data plus the per-frame sampler. Names, defaults and ranges are
//! Operandi's own and *provisional* (PHYS-Q15).
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::scene::{Item, Scene};

/// The weight map Follow reads by default.
pub const FOLLOW_MAP: &str = "Follow";
/// A few swings a second: flesh on a walking figure.
pub const FREQUENCY: f64 = 3.0;
/// Settles after a couple of swings.
pub const DAMPING: f64 = 0.3;
/// The fastest spring a cloth may ask for, cycles per second.
pub const MAX_FREQUENCY: f64 = 1000.0;
/// The most damping (well past settling without overshoot at 1).
pub const MAX_DAMPING: f64 = 10.0;

/// A cloth's pull toward its animation. Left out of the file while it is
/// the default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FollowAnimation {
    pub on: bool,
    /// How fast a fully weighted point springs back, cycles per second.
    pub frequency: f64,
    /// The spring's damping ratio: 0 swings on, 1 settles without
    /// overshooting.
    pub damping: f64,
    /// The weight map that says how strongly each point follows (1 moves
    /// exactly with the animation, lower swings looser, 0 is free).
    /// Missing from the mesh: every point is pulled by the full spring.
    pub map: String,
}

impl Default for FollowAnimation {
    fn default() -> Self {
        Self {
            on: false,
            frequency: FREQUENCY,
            damping: DAMPING,
            map: FOLLOW_MAP.to_string(),
        }
    }
}

impl FollowAnimation {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// One change to a cloth's Follow Animation.
#[derive(Clone, Debug, PartialEq)]
pub enum FollowEdit {
    On(bool),
    Frequency(f64),
    Damping(f64),
    Map(String),
}

impl FollowEdit {
    pub fn label(&self) -> &'static str {
        match self {
            FollowEdit::On(_) => "Follow Animation",
            FollowEdit::Frequency(_) => "Follow Frequency",
            FollowEdit::Damping(_) => "Follow Damping",
            FollowEdit::Map(_) => "Follow Map",
        }
    }

    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        let between = |name: &str, v: f64, hi: f64| {
            if v.is_finite() && (0.0..=hi).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be between 0 and {hi}"))
            }
        };
        match self {
            FollowEdit::On(_) => Ok(()),
            FollowEdit::Frequency(v) => between("Follow Frequency", *v, MAX_FREQUENCY),
            FollowEdit::Damping(v) => between("Follow Damping", *v, MAX_DAMPING),
            FollowEdit::Map(name) if name.trim().is_empty() => {
                Err("Name the Follow weight map".into())
            }
            FollowEdit::Map(_) => Ok(()),
        }
    }

    pub fn apply(&self, f: &mut FollowAnimation) {
        match self {
            FollowEdit::On(v) => f.on = *v,
            FollowEdit::Frequency(v) => f.frequency = *v,
            FollowEdit::Damping(v) => f.damping = *v,
            FollowEdit::Map(v) => f.map = v.trim().to_string(),
        }
    }

    /// The block as `operandi.physics.cloth.list` shows it.
    pub fn json(f: &FollowAnimation) -> serde_json::Value {
        serde_json::json!({
            "follow": f.on,
            "followFrequency": f.frequency,
            "followDamping": f.damping,
            "followMap": f.map,
        })
    }
}

/// Whether the scene has a cloth with Follow Animation set
/// (`scene-features/follow_cloth.feature`).
pub(crate) fn has_follow_cloth(scene: &Scene) -> bool {
    scene
        .cloths()
        .filter_map(Item::cloth)
        .any(|c| !c.follow.is_default())
}

/// Per point of `mesh`, its weight in map `name`, 0 to 1; empty when the
/// mesh has no such map (every point follows fully).
pub fn follow_weights(mesh: &crate::Mesh, name: &str) -> Vec<f32> {
    let Some(map) = mesh.attributes.typed_maps.get(name) else {
        return Vec::new();
    };
    let mut out = vec![0.0; mesh.vertices.len()];
    for (v, w) in &map.points {
        if let (Some(slot), Some(&w)) = (out.get_mut(*v as usize), w.first()) {
            *slot = (w as f32).clamp(0.0, 1.0);
        }
    }
    out
}

#[cfg(feature = "physics")]
pub(crate) use sampler::add_follow;

#[cfg(feature = "physics")]
mod sampler {
    use operandi_physics as op;

    use super::{FollowAnimation, follow_weights};
    use crate::meshops::evaluate::{Purpose, evaluate};
    use crate::{Result, Scene};

    /// Gives cloth `cloth` (item `id`) its pull toward the item's own
    /// animation from frame `first` to `last`, and starts it from the
    /// shape at `first`. Listed after a solid, so the solid's added
    /// points follow too.
    pub(crate) fn add_follow(
        scene: &Scene,
        id: u64,
        follow: &FollowAnimation,
        cloth: &mut op::ClothDesc,
        (first, last): (i32, i32),
    ) -> Result<()> {
        let item = scene.item(id).ok_or("the cloth item is gone")?;
        let weights = follow_weights(&item.mesh, &follow.map);
        let frames = animated_points(scene, id, (first, last))?;
        if frames[0].len() != cloth.points.len() {
            return Err("Follow Animation: the animation changes the mesh's points".into());
        }
        cloth.points = frames[0].clone();
        let desc = op::FollowDesc {
            frequency: follow.frequency as f32,
            damping: follow.damping as f32,
            weights,
            first_frame: first,
            frames,
        };
        cloth.extensions.push(desc.extension());
        Ok(())
    }

    /// Item `id`'s points in world space, once per frame from `first` to
    /// `last`, as its animation, rig and Mesh Stack shape them: without
    /// its own simulated points.
    fn animated_points(
        scene: &Scene,
        id: u64,
        (first, last): (i32, i32),
    ) -> Result<Vec<Vec<op::Vec3>>> {
        let runtime = crate::mesh_stack::Runtime::default();
        let eval = crate::eval_state::EvalState::default();
        let mut unsimulated = scene.clone();
        unsimulated.cloth_points = Default::default();
        let rate = scene.time.rate;
        let mut frames: Vec<Vec<op::Vec3>> = Vec::new();
        for frame in first..=last.max(first) {
            let tick = rate.tick_of(frame.into());
            let posed = crate::animation::evaluate_at(&unsimulated, tick);
            let shown = evaluate(&posed, &runtime, &eval, tick, Purpose::Final);
            let world = shown.world_matrix(id)?;
            let item = shown.item(id).ok_or("the cloth item is gone")?;
            let points: Vec<op::Vec3> = (item.mesh.vertices.iter())
                .map(|p| world.transform_point3(*p).as_vec3().to_array())
                .collect();
            if !points.iter().flatten().all(|v| v.is_finite()) {
                return Err("Follow Animation: a point isn't finite".into());
            }
            if frames.first().is_some_and(|f| f.len() != points.len()) {
                return Err("Follow Animation: the animation changes the mesh's points".into());
            }
            frames.push(points);
        }
        Ok(frames)
    }
}
