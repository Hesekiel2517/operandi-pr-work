//! Bond strength by falloff (physics stage 8c): `operandi.physics.constraint.strength`
//! scales the Break Force and Break Torque of the selected bonds by
//! `factor`, as much as the active falloff weighs each bond's position.
//! Weight 1 takes the whole factor, weight 0 leaves the bond as it is, so
//! a Radial falloff round a corner makes that corner brittle (factor
//! below 1) or tough (above 1) while the rest of the mesh keeps its glue.
//! With no falloff every bond gets the whole factor.
//!
//! Selecting a shattered group (or its Bonds group, or some pieces) picks
//! every constraint under it or joined to it. Only falloffs that weigh a
//! position (Linear, Radial, Cylinder, Noise, Invert) can be read at a
//! bond; the others weigh mesh points and are refused.
//!
//! Operandi's own design; the name is *provisional* (PHYS-Q18).
use std::collections::BTreeSet;

use glam::DVec3;

use crate::falloff::{Falloff, PointInputs};
use crate::{Editor, Result, Scene};

/// The largest factor (and the smallest is its inverse).
pub const MAX_FACTOR: f64 = 1000.0;

impl Editor {
    /// Scale the break limits of the constraints among or under `items`.
    pub(crate) fn physics_bond_strength(&mut self, items: &[u64], factor: f64) -> Result<()> {
        if !(factor.is_finite() && (1.0 / MAX_FACTOR..=MAX_FACTOR).contains(&factor)) {
            return Err(format!(
                "factor is from {} to {MAX_FACTOR}",
                1.0 / MAX_FACTOR
            ));
        }
        let falloff = self.active_falloff();
        if let Some(f) = &falloff
            && !reads_position_only(f)
        {
            return Err(
                "Bond strength reads only Linear, Radial, Cylinder and Noise falloffs".into(),
            );
        }
        let bonds = bonds_among(&self.scene, items);
        if bonds.is_empty() {
            return Err(
                "Select bonds, the shattered pieces or their group: none of them has a Break Force"
                    .into(),
            );
        }
        let before = self.scene.clone();
        for id in bonds {
            let at = self.scene.world_matrix(id)?.transform_point3(DVec3::ZERO);
            let w = falloff.as_ref().map_or(1.0, |f| {
                f.weight_at(at, 0, PointInputs::default()).clamp(0.0, 1.0)
            });
            let scale = 1.0 + (factor - 1.0) * w;
            if let Some(c) = self
                .scene
                .item_mut(id)
                .and_then(|i| i.physics_constraint_mut())
            {
                c.break_force = c.break_force.map(|v| v * scale);
                c.break_torque = c.break_torque.map(|v| v * scale);
            }
        }
        self.record("Bond Strength".into(), before);
        Ok(())
    }
}

/// Whether every layer of `f` weighs a position alone.
fn reads_position_only(f: &crate::ActiveFalloff) -> bool {
    std::iter::once(f.first)
        .chain(f.added.iter().map(|&(l, _)| l))
        .all(|l| {
            matches!(
                l,
                Falloff::Linear(_)
                    | Falloff::Radial(_)
                    | Falloff::Cylinder(_)
                    | Falloff::Noise(_)
                    | Falloff::Invert
            )
        })
}

/// The constraints with a break limit that are among `items`, under one
/// of them, or joined to one of them.
pub fn bonds_among(scene: &Scene, items: &[u64]) -> Vec<u64> {
    let picked: BTreeSet<u64> = items.iter().copied().collect();
    let under = |mut id: u64| loop {
        if picked.contains(&id) {
            return true;
        }
        match scene.item(id).and_then(|i| i.parent) {
            Some(p) => id = p,
            None => return false,
        }
    };
    scene
        .physics_constraints()
        .filter(|item| {
            let Some(c) = item.physics_constraint() else {
                return false;
            };
            (c.break_force.is_some() || c.break_torque.is_some())
                && (under(item.id)
                    || c.body_a.is_some_and(|b| picked.contains(&b))
                    || c.body_b.is_some_and(|b| picked.contains(&b)))
        })
        .map(|item| item.id)
        .collect()
}
