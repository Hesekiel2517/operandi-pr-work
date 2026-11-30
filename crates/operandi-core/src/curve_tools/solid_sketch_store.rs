//! Solid Sketch data kept with the mesh (spec `solid-sketch` v0.3, section
//! 10, [OP]): the node tree and the session's options as a mesh attribute,
//! not as hidden polygons, so it saves with the scene, copies with the item
//! and never reaches exported files as stray lines (spec 8.14, 8.16).
use crate::solid_sketch::{SketchOptions, SolidSketch};
use crate::{Editor, Mesh, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredSketch {
    pub sketch: SolidSketch,
    pub options: SketchOptions,
    /// Current node when the tool was dropped (Q10: picked up as current).
    #[serde(default)]
    pub current: Option<usize>,
}

/// The mesh's stored sketch, if it has a valid one.
pub fn stored(mesh: &Mesh) -> Option<StoredSketch> {
    mesh.attributes
        .solid_sketch
        .as_deref()
        .filter(|s| s.sketch.validate().is_ok())
        .cloned()
}

/// What activating Solid Sketch on the active mesh needs to ask (spec 5.5):
/// `None` when there is no stored sketch; otherwise how many of the layer's
/// polygons the sketch didn't make. Picking it up keeps those (#128).
pub fn resume_question(editor: &Editor) -> Option<usize> {
    let item = editor.scene.active().filter(|i| i.is_mesh())?;
    let data = stored(&item.mesh)?;
    let made = sketch_polygons(&item.mesh, &data).len();
    Some(item.mesh.faces.len().saturating_sub(made))
}

/// The polygons of `mesh` the stored sketch made: rebuilding its cage gives
/// the same points, so a polygon whose points match a cage polygon's is the
/// sketch's. Polygons edited since the Drop no longer match and are left as
/// plain polygons (provisional, SS-Q17).
pub fn sketch_polygons(mesh: &Mesh, data: &StoredSketch) -> Vec<u32> {
    let Ok(cage) = data.sketch.cage(&data.options) else {
        return Vec::new();
    };
    // Points rounded to a nanometre grid: the rebuilt cage comes
    // from the same nodes, so its points match to rounding only.
    let key = |m: &Mesh, f: &crate::Face| -> Vec<[i64; 3]> {
        let mut k: Vec<[i64; 3]> = f
            .vertices
            .iter()
            .map(|&v| {
                let p = m.vertices[v as usize] * 1e9;
                [p.x.round() as i64, p.y.round() as i64, p.z.round() as i64]
            })
            .collect();
        k.sort_unstable();
        k
    };
    let mut wanted: HashMap<Vec<[i64; 3]>, usize> = HashMap::new();
    for f in &cage.faces {
        *wanted.entry(key(&cage, f)).or_default() += 1;
    }
    let mut made = Vec::new();
    for (i, f) in mesh.faces.iter().enumerate() {
        if let Some(n) = wanted.get_mut(&key(mesh, f))
            && *n > 0
        {
            *n -= 1;
            made.push(i as u32);
        }
    }
    made
}

/// `mesh` without the stored sketch's polygons and the points only they
/// used: what picking the sketch up again rebuilds on top of (#128).
pub fn without_sketch(mesh: &Mesh, data: &StoredSketch) -> Result<Mesh> {
    let made = sketch_polygons(mesh, data);
    let mut base = if made.is_empty() {
        mesh.clone()
    } else {
        crate::delete_geometry(mesh, &made, &[])?
    };
    base.attributes.solid_sketch = None;
    Ok(base)
}

impl Editor {
    /// `operandi.solidSketch.strip`: removes the sketch data from the
    /// selected meshes, leaving plain polygons. One undo step.
    pub(crate) fn strip_solid_sketch(&mut self) -> Result<()> {
        if self.session.has_active_task() {
            return Err("Drop or Cancel the active tool before stripping sketch data".into());
        }
        let ids = self.scene.selected_items();
        let mut candidate = self.scene.clone();
        let mut stripped = 0;
        for item in candidate.items.iter_mut().filter(|i| ids.contains(&i.id)) {
            if item.mesh.attributes.solid_sketch.is_some() {
                let mut mesh = Mesh::clone(&item.mesh);
                mesh.attributes.solid_sketch = None;
                item.mesh = mesh.into();
                stripped += 1;
            }
        }
        if stripped == 0 {
            return Err("The selected meshes have no Solid Sketch data".into());
        }
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record("Strip Solid Sketch".into(), before);
        Ok(())
    }
}
