//! What a scene's shown simulation was last built from
//! (`Scene::physics_shown`).
//!
//! `Editor::physics_show_current` runs after every frame a Simulate
//! steps, every time change and every edit. Building the poses, points,
//! cloth and smoke of the current frame again each time cost a pass over
//! every particle (and a new point mesh for whoever reads it) although
//! the frame on screen hadn't changed. With this it builds them only
//! when what they are made from did.
use std::sync::Arc;

use glam::DMat4;

use crate::Scene;
use crate::physics_cloth::ClothPoints;
use crate::physics_items::PhysicsPoses;
use crate::physics_particles::ParticlePoints;
use crate::physics_runtime::FrameStatus;
use crate::physics_smoke::SmokeFiles;

/// Everything the shown simulation is built from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShownKey {
    /// The runtime's runs as they are: a new number whenever a setup, a
    /// solver's items or a whole cache is replaced. Under one number a
    /// frame's result only changes together with its status.
    pub epoch: u64,
    /// Each solver's shown frame and that frame's state in its cache;
    /// `None` at or before the solver's start, where nothing is shown.
    pub frames: Vec<(u64, Option<(i64, FrameStatus)>)>,
    /// The world matrix of each item whose points or smoke are stored
    /// against it.
    pub worlds: Vec<(u64, DMat4)>,
}

/// The key a scene's shown simulation was built from, with what was
/// built: the snapshots tell when someone else replaced one since.
/// Shared by scene copies, never saved, and equal to any other, like
/// the snapshots themselves.
#[derive(Clone, Default)]
pub struct PhysicsShown(Option<Arc<Built>>);

struct Built {
    key: ShownKey,
    poses: PhysicsPoses,
    points: ParticlePoints,
    cloth: ClothPoints,
    smoke: SmokeFiles,
}

impl PhysicsShown {
    /// `scene`'s shown simulation, just built from `key`.
    pub fn of(key: ShownKey, scene: &Scene) -> Self {
        Self(Some(Arc::new(Built {
            key,
            poses: scene.physics_poses.clone(),
            points: scene.particle_points.clone(),
            cloth: scene.cloth_points.clone(),
            smoke: scene.smoke_files.clone(),
        })))
    }

    /// Whether `scene` still shows what was built from `key`.
    pub fn shows(&self, key: &ShownKey, scene: &Scene) -> bool {
        self.0.as_ref().is_some_and(|built| {
            built.key == *key
                && built.poses.same_snapshot(&scene.physics_poses)
                && built.points.same_snapshot(&scene.particle_points)
                && built.cloth.same_snapshot(&scene.cloth_points)
                && built.smoke.same_snapshot(&scene.smoke_files)
        })
    }
}

impl PartialEq for PhysicsShown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for PhysicsShown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PhysicsShown")
    }
}
