//! Morph maps through the flat interchange formats (spec
//! SPEC-FBX-GLTF-MORPHS, FXM-xx / GLM-xx), shared by the FBX and glTF
//! readers and writers.
//!
//! - Export: every morph map, in the mesh's kept order, as offsets from
//!   the base (an absolute map as value − base, FXM-03 / GLM-01). Only
//!   points whose offset isn't zero are listed (FXM-03 v1.1).
//! - Import: each blend shape or morph target becomes a relative morph
//!   map, the file's order kept (FXM-10 / GLM-02).
use crate::Mesh;
use crate::scene_items::{morph_maps, vertex_map_order};
use crate::statistics::MapKind;
use glam::{DMat3, DMat4, DVec3};
use std::collections::BTreeMap;

/// One morph map to write: its name and the offset of every point that
/// moves, by point index.
pub(super) struct ExportMorph {
    pub name: String,
    pub offsets: BTreeMap<u32, DVec3>,
}

/// The mesh's morph maps to write, in kept order (FXM-02, GLM-01).
pub(super) fn exported(mesh: &Mesh) -> Vec<ExportMorph> {
    vertex_map_order::ordered(mesh, MapKind::Morph)
        .into_iter()
        .filter_map(|name| {
            let offsets = morph_maps::offsets(mesh, &name)?
                .iter()
                .filter(|(_, d)| **d != DVec3::ZERO)
                .map(|(&v, &d)| (v, d))
                .collect();
            Some(ExportMorph { name, offsets })
        })
        .collect()
}

/// Morph-kind typed maps (from other formats) that FBX and glTF don't
/// write, by name, for the export notes.
pub(super) fn not_exported(mesh: &Mesh) -> Vec<String> {
    let a = &mesh.attributes;
    vertex_map_order::ordered(mesh, MapKind::Morph)
        .into_iter()
        .filter(|n| !a.relative_morphs.contains_key(n))
        .collect()
}

/// Takes `mesh`'s morph values from item space to world space with the
/// points: offsets by the linear part, absolute positions like points.
pub(super) fn to_world(mesh: &mut Mesh, matrix: DMat4) {
    let linear = DMat3::from_mat4(matrix);
    let a = &mut *mesh.attributes;
    let absolutes = &a.absolute_morphs;
    for (name, values) in &mut a.relative_morphs {
        let absolute = absolutes.contains(name);
        for d in values.values_mut() {
            *d = if absolute {
                matrix.transform_point3(*d)
            } else {
                linear * *d
            };
        }
    }
}

/// Puts the file's morphs on the built mesh as relative morph maps, in
/// file order. `remap` takes a file point to its mesh point (`u32::MAX`:
/// left out because no polygon uses it); zero offsets aren't stored.
/// A name already taken gets " 2", " 3"... added.
pub(super) fn add_imported(
    mesh: &mut Mesh,
    morphs: Vec<(String, BTreeMap<u32, DVec3>)>,
    remap: &[u32],
) {
    if morphs.is_empty() {
        return;
    }
    let mut order: Vec<String> = Vec::with_capacity(morphs.len());
    for (name, offsets) in morphs {
        let name = free_name(mesh, &name);
        let kept: BTreeMap<u32, DVec3> = offsets
            .into_iter()
            .filter(|(_, d)| *d != DVec3::ZERO && d.is_finite())
            .filter_map(|(v, d)| {
                let p = *remap.get(v as usize)?;
                (p != u32::MAX).then_some((p, d))
            })
            .collect();
        mesh.attributes.relative_morphs.insert(name.clone(), kept);
        order.push(name);
    }
    vertex_map_order::record_file_order(mesh, MapKind::Morph, &order);
}

/// `name`, or `name 2`, `name 3`... when the mesh already has that morph.
fn free_name(mesh: &Mesh, name: &str) -> String {
    let taken = |n: &str| mesh.attributes.relative_morphs.contains_key(n);
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|i| format!("{name} {i}"))
        .find(|n| !taken(n))
        .expect("some suffix is free")
}

/// Items whose Mesh Stack has a Morph Influence: its Strength isn't
/// written yet (FXM-04, GLM-01 wait for the Morph Influence build), so
/// the export notes name them.
pub(super) fn influence_notes(scene: &crate::Scene, notes: &mut Vec<String>) {
    for item in scene.items.iter().filter(|i| i.visible && i.is_mesh()) {
        let driven = (item.mesh_stack.as_ref())
            .is_some_and(|s| s.ops.iter().any(|op| op.kind.is_morph_influence()));
        if driven {
            notes.push(format!(
                "{}: Morph Influence strength not written yet; its morphs are written at 0 %",
                item.name
            ));
        }
    }
}
