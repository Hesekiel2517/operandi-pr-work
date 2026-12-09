//! Alembic (.abc) through the Alembic library (BSD-3-Clause), in the
//! `operandi-alembic` crate.
//!
//! Read (#916): the file's transform hierarchy comes in as items with their
//! own local transforms, as glTF's node tree does (`gltf_scene.rs`), so
//! parts keep their centers and pivots and empty nodes (nulls, locators)
//! are kept:
//! - a transform node holding exactly one mesh and no other node (Alembic's
//!   `part` → `part_Shape` pair) becomes one mesh item, named after the
//!   node, with the mesh's points in its own space;
//! - any other transform node becomes a Group Locator, its meshes mesh
//!   items under it;
//! - only the top items turn to the scene's up axis.
//!
//! Each mesh is read at its first sample, the `uv` parameter as Texture and
//! the `N` parameter as the imported normal map (as OBJ `vn`, OI-14..20).
//! Written: one polygon mesh per visible item, world space, with Texture
//! UVs. Ogawa archives only; Alembic has no unit, so numbers are metres, Y
//! up. Animation, curves, points, cameras, face sets and materials are not
//! read or written.
use super::gltf_scene::transform;
use super::import_steps::{BUILDING_MESHES, CANCELED, CHECKING, Steps};
use super::{RawFace, RawMesh, WorldMesh, add_mesh_item, built_mesh, checked_scene};
use crate::{Result, Scene};
use glam::{DMat3, DMat4, DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The scale an item keeps on an axis the file's transform flattens to
/// (almost) nothing: well above the 1e-8 `Scene::validate` refuses, and
/// still flat to the eye at any size Operandi works in.
const FLATTENED_SCALE: f64 = 1e-6;

/// The archive at `path` as a new scene; `turn` takes the file's axes to
/// the scene's.
pub(super) fn import(
    path: &Path,
    stem: &str,
    turn: DMat3,
    notes: &mut Vec<String>,
    steps: Steps,
) -> Result<Scene> {
    let archive = operandi_alembic::read(path).map_err(|e| format!("Invalid Alembic file: {e}"))?;
    steps.at(BUILDING_MESHES, "Building the meshes")?;
    let mut builder = Builder {
        scene: Scene::default(),
        turn: DMat4::from_mat3(turn),
        notes: BTreeSet::new(),
        untriangulated: 0,
        first: None,
        total: archive
            .meshes
            .iter()
            .map(|m| m.face_counts.len())
            .sum::<usize>()
            .max(1),
        built: 0,
        steps,
    };
    builder.build(archive, stem)?;
    notes.extend(std::mem::take(&mut builder.notes));
    checked_scene(
        builder.scene,
        builder.first,
        notes,
        builder.untriangulated,
        steps,
    )
}

/// The scene being built from an archive.
struct Builder<'a> {
    scene: Scene,
    turn: DMat4,
    /// Notes, each once (the shear note would repeat per node).
    notes: BTreeSet<String>,
    untriangulated: usize,
    /// The first mesh item, selected at the end.
    first: Option<u64>,
    /// Polygons in the file, and built so far, for the progress bar.
    total: usize,
    built: usize,
    steps: Steps<'a>,
}

impl Builder<'_> {
    fn build(&mut self, archive: operandi_alembic::Archive, stem: &str) -> Result<()> {
        let operandi_alembic::Archive { nodes, meshes } = archive;
        // Each node's meshes, and how many nodes each node holds.
        let mut held: BTreeMap<Option<usize>, Vec<operandi_alembic::Mesh>> = BTreeMap::new();
        for mesh in meshes {
            held.entry(mesh.node).or_default().push(mesh);
        }
        let mut child_nodes = vec![0usize; nodes.len()];
        for node in &nodes {
            if let Some(p) = node.parent {
                child_nodes[p] += 1;
            }
        }
        for mesh in held.remove(&None).unwrap_or_default() {
            self.mesh_item(mesh, None, stem, self.turn)?;
        }
        let mut ids: Vec<u64> = Vec::with_capacity(nodes.len());
        for (i, node) in nodes.into_iter().enumerate() {
            let parent = match node.parent {
                Some(p) => Some(
                    *ids.get(p)
                        .ok_or("Alembic: a node comes before its parent")?,
                ),
                None => None,
            };
            let local = DMat4::from_cols_array(&node.matrix);
            let matrix = if parent.is_none() {
                self.turn * local
            } else {
                local
            };
            let mut mine = held.remove(&Some(i)).unwrap_or_default();
            // `part` → `part_Shape`: the node and its one mesh are one item.
            let merged = if child_nodes[i] == 0 && mine.len() == 1 {
                let mut mesh = mine.pop().expect("one mesh");
                mesh.name.clone_from(&node.name);
                self.mesh_item(mesh, parent, stem, matrix)?
            } else {
                None
            };
            let id = match merged {
                Some(id) => id,
                None => {
                    let id = self
                        .scene
                        .add_group_locator_named(Some(node.name.clone()))?;
                    self.place(id, parent, matrix);
                    id
                }
            };
            for mesh in mine {
                self.mesh_item(mesh, Some(id), stem, DMat4::IDENTITY)?;
            }
            ids.push(id);
        }
        Ok(())
    }

    /// `mesh` as a mesh item under `parent` at `matrix`, named after the
    /// mesh (`fallback` when it has no name); `None` when it has no
    /// polygons to keep.
    fn mesh_item(
        &mut self,
        mesh: operandi_alembic::Mesh,
        parent: Option<u64>,
        fallback: &str,
        matrix: DMat4,
    ) -> Result<Option<u64>> {
        if self.steps.canceled() {
            return Err(CANCELED.into());
        }
        self.built += mesh.face_counts.len();
        let raw = raw_mesh(mesh, fallback)?;
        let name = raw.name.clone();
        let mut notes = Vec::new();
        let built = built_mesh(raw, &mut notes, &mut self.untriangulated)?;
        self.notes.extend(notes);
        let Some(built) = built else {
            return Ok(None);
        };
        let id = add_mesh_item(&mut self.scene, name, built, false)?;
        self.first.get_or_insert(id);
        self.place(id, parent, matrix);
        let done = self.built as f32 / self.total as f32;
        self.steps
            .within(BUILDING_MESHES, CHECKING, done, "Building the meshes")?;
        Ok(Some(id))
    }

    fn place(&mut self, id: u64, parent: Option<u64>, matrix: DMat4) {
        let mut t = transform(matrix, "Alembic", &mut self.notes);
        // An item can't scale an axis to nothing (Scene::validate refuses
        // 1e-8 or less): a node that flattens one keeps a sliver of it.
        let flat = t.scale.abs().cmplt(DVec3::splat(FLATTENED_SCALE));
        if flat.any() {
            let sign = t.scale.signum();
            t.scale = DVec3::select(flat, sign * FLATTENED_SCALE, t.scale);
            self.notes.insert(format!(
                "Some Alembic transforms flattened an axis; they keep a scale of {FLATTENED_SCALE} on it"
            ));
        }
        // The item was just added: look from the end, so a file of 100,000
        // parts doesn't search the whole list for each (huge-scene B1).
        if let Some(item) = self.scene.items.iter_mut().rev().find(|i| i.id == id) {
            item.parent = parent;
            item.transform = t;
        }
    }
}

/// One mesh read from the archive as a raw mesh in its own space.
fn raw_mesh(m: operandi_alembic::Mesh, fallback: &str) -> Result<RawMesh> {
    let mut raw = RawMesh {
        name: if m.name.is_empty() {
            fallback.to_owned()
        } else {
            m.name
        },
        points: m.points.iter().map(|p| DVec3::from_array(*p)).collect(),
        ..Default::default()
    };
    let mut at = 0usize;
    for &count in &m.face_counts {
        let n = usize::try_from(count).map_err(|_| "Alembic: negative polygon size")?;
        let corners = m
            .indices
            .get(at..at + n)
            .ok_or("Alembic: polygon sizes run past the index list")?;
        let mut vertices = Vec::with_capacity(n);
        for &i in corners {
            vertices.push(u32::try_from(i).map_err(|_| "Alembic: negative point index")?);
        }
        let uv = m.uvs.as_ref().map(|u| {
            u[at..at + n]
                .iter()
                .map(|t| DVec2::new(t[0] as f64, t[1] as f64))
                .collect()
        });
        // One per corner, in `faces` order (`RawMesh::corner_normals`).
        if let Some(normals) = &m.normals {
            raw.corner_normals.extend(
                normals[at..at + n]
                    .iter()
                    .map(|v| crate::CornerNormal::new(DVec3::from_array(v.map(f64::from)))),
            );
        }
        raw.faces.push(RawFace {
            vertices,
            uv,
            ..Default::default()
        });
        at += n;
    }
    Ok(raw)
}

pub(super) fn write(path: &Path, meshes: &[WorldMesh], notes: &mut Vec<String>) -> Result<()> {
    let mut names = std::collections::BTreeSet::new();
    let mut lines = 0;
    let mut out = Vec::new();
    for m in meshes {
        lines += m.polyline.iter().filter(|&&p| p).count();
        let faces: Vec<usize> = m.surface_faces().collect();
        if faces.is_empty() {
            continue;
        }
        // Alembic children need unique, non-empty names without slashes.
        let base = m.name.replace('/', "_");
        let base = if base.trim().is_empty() {
            "Mesh".to_owned()
        } else {
            base
        };
        let mut name = base.clone();
        let mut n = 2;
        while !names.insert(name.clone()) {
            name = format!("{base} {n}");
            n += 1;
        }
        let mut mesh = operandi_alembic::Mesh {
            name,
            points: m.mesh.vertices.iter().map(|p| p.to_array()).collect(),
            uvs: m.uvs.as_ref().map(|_| Vec::new()),
            ..Default::default()
        };
        for f in faces {
            let face = &m.mesh.faces[f];
            mesh.face_counts.push(face.vertices.len() as i32);
            mesh.indices.extend(face.vertices.iter().map(|&v| v as i32));
            if let Some(uvs) = &mut mesh.uvs {
                for c in 0..face.vertices.len() {
                    let t = m
                        .uvs
                        .as_ref()
                        .and_then(|u| u.get(f))
                        .and_then(|u| u.get(c).copied().flatten())
                        .unwrap_or(DVec2::ZERO);
                    uvs.push([t.x as f32, t.y as f32]);
                }
            }
        }
        out.push(mesh);
    }
    if lines > 0 {
        notes.push(format!(
            "{lines} polyline(s) skipped: Alembic export writes polygons only"
        ));
    }
    operandi_alembic::write(path, &[], &out).map_err(|e| format!("Cannot write Alembic: {e}"))
}
