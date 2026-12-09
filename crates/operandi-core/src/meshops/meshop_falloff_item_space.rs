//! Opening a scene saved before Mesh Stack falloffs were read in item
//! space (FLS-01/02, native version 110; FLS-Q-OLD, Jason 2026-12-09: fix
//! on open, so saved scenes look as they did).
//!
//! Before version 110 a falloff linked into an op was read in the world:
//! a point of the mesh went through `falloff_world⁻¹ · mesh_world`, and a
//! new falloff item copied its mesh's parent and transform, so its layers
//! read in that mesh's space. Since 110 the falloff's own transform is an
//! item-space placement (`falloff_placement`). Opening an older scene
//! gives each linked falloff the placement that makes the new reading
//! the old one for its mesh: `mesh_world⁻¹ · falloff_world`, as its own
//! transform channels. A falloff made by the old Add (same transform and
//! parent as its mesh) so becomes an untransformed one.
//!
//! - A falloff shared by meshes with different transforms can match only
//!   one: the first item in the item order whose stack links it, directly
//!   or through a falloff group (the selection plays no part, so opening
//!   the same file always gives the same scene).
//! - A placement with a lean goes into the falloff's shear; one that
//!   can't be split (squashed flat) leaves the falloff as it was, as does
//!   a mesh squashed flat or a broken hierarchy.
//! - Falloffs no op links, and falloff groups (which have no placement of
//!   their own), are left alone. Keyed transform channels keep their
//!   keys: the converted values hold at the saved time only.
use crate::{Scene, Transform};
use glam::DMat4;
use std::collections::{BTreeMap, BTreeSet};

/// Below this |determinant| a mesh's world matrix squashes it flat and has
/// no inverse (as `FLAT_PLACEMENT` in meshop_tool_chain.rs).
const FLAT: f64 = 1e-18;
/// Rounding room, relative to a matrix's largest entry: the room
/// `set_local_transform` allows when it checks its channels.
const ROUNDING: f64 = 1e-9;

/// Whether a build before native version 110, reading falloffs in the
/// world, would shape some mesh differently: a linked falloff whose own
/// placement isn't where its world placement sits on one of its users.
/// A scene where both readings agree (everything at the origin, say)
/// keeps its older number.
pub(crate) fn reads_differently_in_the_world(scene: &Scene) -> bool {
    uses(scene)
        .into_iter()
        .any(|(id, user)| old_placement(scene, id, user).is_some())
}

/// Each linked falloff (groups opened, at any depth) with each mesh item
/// whose stack links it, in the item order.
fn uses(scene: &Scene) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for item in scene.items.iter() {
        let ops = item.mesh_stack.iter().flat_map(|s| &s.ops);
        let mut reach = BTreeSet::new();
        for link in ops.flat_map(|op| &op.falloffs) {
            scene.falloff_reach(link.falloff, &mut reach);
        }
        out.extend(reach.into_iter().map(|falloff| (falloff, item.id)));
    }
    out
}

/// Each linked falloff and the first mesh item in the item order whose
/// stack links it.
fn first_users(scene: &Scene) -> BTreeMap<u64, u64> {
    let mut out = BTreeMap::new();
    for (falloff, user) in uses(scene) {
        out.entry(falloff).or_insert(user);
    }
    out
}

/// Falloff `id`'s placement in the space of mesh `user` that reads it as
/// the world-space reading of older versions did, when it differs from
/// the one it has. `None` to leave it as it is.
fn old_placement(scene: &Scene, id: u64, user: u64) -> Option<DMat4> {
    let item = scene.item(id)?;
    if item.falloff.as_ref()?.is_group() {
        return None;
    }
    let mesh = scene.world_matrix(user).ok()?;
    let falloff = scene.world_matrix(id).ok()?;
    if mesh.determinant().abs() < FLAT || !mesh.is_finite() || !falloff.is_finite() {
        return None;
    }
    let placement = mesh.inverse() * falloff;
    (!placement.abs_diff_eq(scene.local_matrix(item), tolerance(placement))).then_some(placement)
}

/// Room for rounding in `m`'s entries.
fn tolerance(m: DMat4) -> f64 {
    ROUNDING
        * m.abs()
            .to_cols_array()
            .iter()
            .fold(1., |a: f64, &b| a.max(b))
}

/// Gives every falloff an op links its pre-version-110 meaning in item
/// space (see the module notes). For `settle_document`, on scenes older
/// than version 110 only.
pub(crate) fn place_in_item_space(scene: &mut Scene) {
    // All worked out first, so a falloff moved here can't change what
    // another (its child, say) is measured against.
    let placements: Vec<(u64, DMat4)> = first_users(scene)
        .into_iter()
        .filter_map(|(id, user)| Some((id, old_placement(scene, id, user)?)))
        .collect();
    for (id, placement) in placements {
        if placement.abs_diff_eq(DMat4::IDENTITY, tolerance(placement)) {
            // The old Add's falloff: clean channels, not rounding noise.
            if let Some(item) = scene.item_mut(id) {
                let (zxy, order) = (item.transform.zxy, item.transform.order);
                item.transform = Transform {
                    zxy,
                    order,
                    ..Transform::default()
                };
            }
            continue;
        }
        // A placement squashed flat can't be channels; it stays as it was.
        let _ = scene.set_local_transform(id, placement, true);
    }
}
