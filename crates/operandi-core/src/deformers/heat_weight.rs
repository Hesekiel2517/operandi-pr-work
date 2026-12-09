//! Heat Weight (`operandi.heatWeight`, Taz' heat_weight kit, beyond Modo):
//! writes a weight map that falls off with the geodesic distance from the
//! selected elements, measured across the surface by the heat method
//! (heat_geodesic.rs).
//!
//! * Start points: the selected points, the ends of the selected edges or
//!   the corners of the selected polygons.
//! * A point at distance `d` from the start gets the falloff `shape` at
//!   `d / distance` (1 at the start, 0 at Distance and beyond). Distance 0
//!   reaches to the farthest point. Constant writes `value` inside Distance.
//! * Invert turns the weights round (`1 − w`).
//! * Only points the start reaches get weights; the map's other weights
//!   are cleared. The map is created when the mesh has none of that name.
use crate::{FalloffShape, Mesh, Mode, Result};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HeatWeightOptions {
    /// The weight map written.
    pub map: String,
    /// Reach in world units; 0 reaches the farthest point.
    pub distance: f64,
    pub shape: FalloffShape,
    /// Constant: `value` everywhere inside Distance instead of a falloff.
    pub constant: bool,
    pub value: f64,
    pub invert: bool,
}

impl Default for HeatWeightOptions {
    fn default() -> Self {
        Self {
            map: "Weight".into(),
            distance: 0.0,
            shape: FalloffShape::Linear,
            constant: false,
            value: 1.0,
            invert: false,
        }
    }
}

impl HeatWeightOptions {
    pub fn validate(&self) -> Result<()> {
        if !(self.distance.is_finite() && self.distance >= 0.0) {
            return Err("Heat Weight: Distance must be 0 or more".into());
        }
        if !self.value.is_finite() {
            return Err("Heat Weight: Value must be a number".into());
        }
        if self.map.trim().is_empty() {
            return Err("Heat Weight: name the weight map".into());
        }
        Ok(())
    }
}

/// The weights `options` gives `mesh` from `sources`, distances in item
/// units (`distance` already divided by the item's scale).
pub fn heat_weights(
    mesh: &Mesh,
    sources: &[u32],
    options: &HeatWeightOptions,
) -> Result<BTreeMap<u32, f64>> {
    options.validate()?;
    if sources.is_empty() {
        return Err("Heat Weight: select points, edges or polygons to start from".into());
    }
    let found = crate::heat_geodesic::heat_distances(mesh, sources)?;
    let far = found.iter().flatten().fold(0f64, |m, &d| m.max(d));
    let reach = if options.distance > 0.0 {
        options.distance
    } else {
        far
    };
    let mut out = BTreeMap::new();
    for (v, d) in found.iter().enumerate() {
        let Some(d) = *d else {
            continue;
        };
        let t = if reach > 0.0 { d / reach } else { 0.0 };
        let mut w = if t > 1.0 + 1e-12 {
            0.0
        } else if options.constant {
            options.value
        } else {
            options.shape.weight(t)
        };
        if options.invert {
            w = 1.0 - w;
        }
        out.insert(v as u32, w);
    }
    Ok(out)
}

/// The start points of the selection in its mode.
pub fn selection_points(mesh: &Mesh, selection: &crate::Selection) -> Vec<u32> {
    let mut points: Vec<u32> = match selection.mode {
        Mode::Vertex => selection.vertices.to_vec(),
        Mode::Edge => selection.edges.iter().flat_map(|&(a, b)| [a, b]).collect(),
        Mode::Polygon => selection
            .faces
            .iter()
            .filter_map(|&f| mesh.faces.get(f as usize))
            .flat_map(|f| f.vertices.iter().copied())
            .collect(),
        Mode::Item | Mode::Center | Mode::Pivot => Vec::new(),
    };
    points.retain(|&v| (v as usize) < mesh.vertices.len());
    points.sort_unstable();
    points.dedup();
    points
}

impl crate::Editor {
    /// One undo step writing the Heat Weight map on the active mesh.
    pub(crate) fn heat_weight(&mut self, options: HeatWeightOptions) -> Result<()> {
        options.validate()?;
        if self.session.live.is_some() {
            return Err("Drop the active tool before Heat Weight".into());
        }
        let item = self
            .scene
            .active()
            .filter(|i| i.is_mesh())
            .ok_or("Select a mesh for Heat Weight")?;
        let id = item.id;
        let scale = crate::scene::uniform_scale(self.scene.world_matrix(id)?);
        let local = HeatWeightOptions {
            distance: options.distance / scale,
            ..options.clone()
        };
        let sources = selection_points(&item.mesh, &self.scene.selection);
        let weights = heat_weights(&item.mesh, &sources, &local)?;
        let mut mesh = (*item.mesh).clone();
        mesh.attributes
            .point_weights
            .insert(options.map.trim().to_owned(), weights);
        if mesh == *item.mesh {
            return Ok(());
        }
        let before = self.scene.clone();
        self.scene.item_mut(id).ok_or("Missing mesh")?.mesh = mesh.into();
        self.record("Heat Weight".into(), before);
        Ok(())
    }
}
