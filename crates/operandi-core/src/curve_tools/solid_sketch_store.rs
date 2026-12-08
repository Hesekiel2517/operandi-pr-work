//! Solid Sketch data kept with the mesh (spec `solid-sketch` v0.3, section
//! 10, [OP]): the node tree and the session's options as a mesh attribute,
//! not as hidden polygons, so it saves with the scene, copies with the item
//! and never reaches exported files as stray lines (spec 8.14, 8.16).
use crate::solid_sketch::{SketchOptions, SolidSketch};
use crate::{Editor, Mesh, Result};
use serde::{Deserialize, Serialize};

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
/// `None` when there is no stored sketch; otherwise how many of the
/// layer's polygons the sketch didn't make. Picking it up keeps them
/// (#128, Jason 2026-11-29, overriding spec 5.5's rebuild of the whole
/// layer).
pub fn resume_question(editor: &Editor) -> Option<usize> {
    let item = editor.scene.active().filter(|i| i.is_mesh())?;
    let data = stored(&item.mesh)?;
    let made = sketch_polygons(&item.mesh, &data).len();
    Some(item.mesh.faces.len().saturating_sub(made))
}

/// The layer's polygons the stored sketch made: those matching a polygon of
/// its cage, point for point (local space, any starting corner). A sketch
/// polygon edited since no longer matches and stays as an ordinary polygon,
/// so picking a sketch up never removes anything it didn't make (#128).
pub(crate) fn sketch_polygons(mesh: &Mesh, data: &StoredSketch) -> Vec<u32> {
    let Ok(cage) = data.sketch.cage(&data.options) else {
        return Vec::new();
    };
    // Positions rounded to 1 µm, sorted: a polygon's key whatever corner
    // it starts at.
    let key = |m: &Mesh, f: usize| -> Option<Vec<[i64; 3]>> {
        let mut points: Vec<[i64; 3]> = m.faces[f]
            .vertices
            .iter()
            .map(|&v| {
                let p = m.vertices.get(v as usize)?;
                Some([p.x, p.y, p.z].map(|c| (c * 1e6).round() as i64))
            })
            .collect::<Option<_>>()?;
        points.sort_unstable();
        Some(points)
    };
    let mut wanted: std::collections::HashMap<Vec<[i64; 3]>, usize> = Default::default();
    for f in 0..cage.faces.len() {
        if let Some(k) = key(&cage, f) {
            *wanted.entry(k).or_default() += 1;
        }
    }
    // The sketch's polygons were appended last, so match from the end.
    let mut made = Vec::new();
    for f in (0..mesh.faces.len()).rev() {
        if let Some(count) = key(mesh, f).and_then(|k| wanted.get_mut(&k))
            && *count > 0
        {
            *count -= 1;
            made.push(f as u32);
        }
    }
    made.reverse();
    made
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
