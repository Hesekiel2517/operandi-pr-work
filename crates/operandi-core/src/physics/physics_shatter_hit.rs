//! Shatter at the hit (physics stage 8c): `impact:hit` aims the Impact
//! pattern at the spot where the mesh is actually struck, instead of a
//! point given by hand.
//!
//! Shatter simulates a copy of the scene with the mesh as one Dynamic body
//! (the body its pieces will make), finds the hardest new contact on it,
//! and carries that contact point back onto the mesh as it is now. The
//! scene itself, its cache and its undo history are untouched.
//!
//! This is the hit of the scene as it is when you shatter: change what
//! strikes the mesh and Shatter again to move the cracks. Breaking where
//! a hit lands while the simulation runs, with no pieces made beforehand,
//! is not built yet (PHYS-Q18c).
use glam::DVec3;

use crate::physics_forces::EventKind;
use crate::physics_items::{PhysicsBody, PhysicsData};
use crate::{Editor, Result};

/// Contacts softer than this share of the hardest one aren't the hit.
const HIT_SHARE: f64 = 0.5;

impl Editor {
    /// Where mesh item `item` is first hit hard, world space, on the mesh
    /// as it is now.
    pub(crate) fn physics_shatter_hit(&self, item: u64) -> Result<DVec3> {
        let mut probe = Editor {
            scene: self.scene.clone(),
            ..Editor::default()
        };
        let source = probe.scene.item_mut(item).ok_or("There is no such item")?;
        if !matches!(source.common.physics.as_deref(), Some(PhysicsData::Body(_))) {
            source.common.physics = Some(Box::new(PhysicsData::Body(PhysicsBody::default())));
        }
        if probe.scene.dynamics_solvers().next().is_none() {
            probe.scene.add_dynamics_solver()?;
        }
        probe.physics_simulate_headless(None)?;
        let hits: Vec<_> = probe
            .physics_events(0.0)
            .into_iter()
            .filter_map(|ev| match ev.kind {
                EventKind::Impact { bodies, impulse } if bodies.contains(&item) => {
                    Some((ev.frame, impulse, DVec3::from(ev.at)))
                }
                _ => None,
            })
            .collect();
        let hardest = hits.iter().map(|h| h.1).fold(0.0, f64::max);
        let (frame, _, at) = hits
            .into_iter()
            // A first touch can report no impulse yet (the contact's force
            // comes a step later); with nothing harder, it is the hit.
            .filter(|h| (h.1 > 0.0 || hardest == 0.0) && h.1 >= hardest * HIT_SHARE)
            .min_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)))
            .ok_or(
                "Nothing hits the mesh in the simulated frames: give impact:[x, y, z] instead",
            )?;
        let t = probe.scene.time.rate.tick_of(frame);
        probe.set_current_time(t, false)?;
        // The body's simulated pose (scene.physics_poses) at that frame.
        let then = probe.scene.world_matrix(item)?;
        let now = self.scene.world_matrix(item)?;
        Ok(now.transform_point3(then.inverse().transform_point3(at)))
    }
}
