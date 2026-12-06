//! Merge Rigid Meshes into a bind mesh (ACS3 port, leftovers batch 3):
//! the rig's rigid meshes become part of one bound mesh, each weighted
//! fully to the joint it followed, so the character is one skinned mesh
//! (for export, say) and moves exactly as before.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From `rs/bind_meshes_op.py`
//! (`BindMeshesOperator.mergeRigidOrProxyMesh`): the rigid mesh's polygons
//! are copied into the bind mesh with a weight map named after its joint's
//! map (or the joint, when the joint deforms nothing yet) at 1, and the
//! joint is connected to the bind mesh's deformer; `rs/bake_op.py` merges
//! every rigid mesh into the resolution's first bind mesh.
//!
//! PROVISIONAL (ACSF-Q57 in docs/SPECIFICATION_QUESTIONS.md): ACS3 does
//! this while baking; here it is its own command. The merged rigid meshes
//! are deleted (otherwise they would show twice); undo brings them back.
//! There must already be a bound mesh to merge into.
use crate::Result;
use crate::item_delete::ChildrenOnDelete;
use crate::rigging::acs3_attach;
use crate::rigging::acs3_bind::is_bound;
use crate::scene::Scene;
use crate::skin_commands::{skin_op, write_skin};

/// The weight a merged rigid mesh's points take in its joint's map: all
/// of it, so they move with the joint alone.
const FULL: f64 = 1.;

fn name(scene: &Scene, id: u64) -> String {
    scene
        .item(id)
        .map_or_else(|| id.to_string(), |i| i.name.clone())
}

/// The bind mesh rigid meshes merge into by default: the first of the
/// rig's bind meshes (the shown resolution's first) that is bound.
pub fn default_target(scene: &Scene, root: u64) -> Option<u64> {
    let rig = scene.character_rig(root)?;
    let shown = acs3_attach::current(rig).map(|r| r.meshes.clone());
    let mut candidates: Vec<u64> = shown.unwrap_or_default();
    candidates.extend(rig.bind_meshes.iter().copied());
    candidates.into_iter().find(|&m| is_bound(scene, rig, m))
}

/// The rig's rigid meshes (its Rigid attachments).
pub fn rigid_meshes(scene: &Scene, root: u64) -> Vec<u64> {
    scene.character_rig(root).map_or_else(Vec::new, |rig| {
        rig.attachments
            .iter()
            .filter(|a| a.kind == acs3_attach::AttachKind::Rigid)
            .map(|a| a.item)
            .collect()
    })
}

/// Merges the rigid meshes `rigid` into bound mesh `into` at rest (run in
/// Setup), then deletes them. Returns how many points were added.
pub fn merge_rigid(scene: &mut Scene, root: u64, rigid: &[u64], into: u64) -> Result<usize> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    if rigid.is_empty() {
        return Err("No rigid meshes to merge".into());
    }
    if !is_bound(scene, &rig, into) {
        return Err(format!("{} isn't bound to this rig", name(scene, into)));
    }
    let (op, mut skin) = skin_op(scene, into)?;
    let to_local = scene.world_matrix(into)?.inverse();
    let mut mesh = scene.item(into).ok_or("No mesh")?.mesh.open().clone();
    let mut added = 0;
    for &r in rigid {
        let joint = rig
            .attachments
            .iter()
            .find(|a| a.item == r && a.kind == acs3_attach::AttachKind::Rigid)
            .map(|a| a.joint)
            .ok_or_else(|| format!("{} isn't a rigid mesh of this rig", name(scene, r)))?;
        // The joint's map in the skin, or a new influence named after it.
        let map = match skin.joints.iter().position(|j| *j == joint) {
            Some(k) => skin.maps[k].clone(),
            None => {
                let map = name(scene, joint);
                skin.joints.push(joint);
                skin.maps.push(map.clone());
                skin.enabled.push(true);
                skin.smooth.push(false);
                map
            }
        };
        let place = to_local * scene.world_matrix(r)?;
        let mut piece = scene
            .item(r)
            .filter(|i| i.is_mesh())
            .ok_or_else(|| format!("{} isn't a mesh", name(scene, r)))?
            .mesh
            .open()
            .clone();
        for v in &mut piece.vertices {
            *v = place.transform_point3(*v);
        }
        let first = mesh.vertices.len();
        crate::mesh_attributes::append_mesh(&mut mesh, piece)?;
        let weights = mesh.attributes.point_weights.entry(map).or_default();
        for i in first..mesh.vertices.len() {
            weights.insert(i as u32, FULL);
        }
        added += mesh.vertices.len() - first;
    }
    scene.item_mut(into).ok_or("No mesh")?.mesh = mesh.into();
    write_skin(scene, into, op, &skin)?;
    acs3_attach::detach(scene, root, rigid)?;
    scene.delete_items(rigid, ChildrenOnDelete::MoveToRoot)?;
    if let Some(c) = scene.character_rig_mut(root) {
        acs3_attach::sync(c, &|id| !rigid.contains(&id));
    }
    Ok(added)
}
