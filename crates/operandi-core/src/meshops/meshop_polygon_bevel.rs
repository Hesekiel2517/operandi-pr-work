//! Polygon Bevel as a Mesh Stack operation (#872).
use super::mesh_stack_builtin::{FRONT_SIDES, check, distance, front_and_sides};
use super::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct BevelOp {
    pub shift: f64,
    pub inset: f64,
    /// Group Polygons: bevel touching polygons as one region.
    pub group: bool,
    pub segments: u32,
    pub auto_weld: bool,
    pub weld_range: f64,
    pub falloff_shift: bool,
    pub falloff_inset: bool,
}
impl Default for BevelOp {
    fn default() -> Self {
        let options = crate::BevelOptions::default();
        Self {
            shift: 0.,
            inset: 0.,
            group: true,
            segments: options.segments,
            auto_weld: options.auto_weld,
            weld_range: options.weld_range,
            falloff_shift: options.falloff_shift,
            falloff_inset: options.falloff_inset,
        }
    }
}

impl BevelOp {
    fn options(&self) -> crate::BevelOptions {
        crate::BevelOptions {
            segments: self.segments,
            auto_weld: self.auto_weld,
            weld_range: self.weld_range,
            falloff_shift: self.falloff_shift,
            falloff_inset: self.falloff_inset,
            ..Default::default()
        }
    }
}

pub(crate) fn entry() -> Arc<dyn OpDef> {
    Arc::new(
        Typed::<BevelOp>::new(
            "poly.bevel.item",
            "Polygon Bevel",
            "Polygon",
            true,
            vec![
                distance("shift", "Shift"),
                distance("inset", "Inset"),
                check("group", "Group Polygons"),
                Field::new(
                    "segments",
                    "Segments",
                    FieldKind::Count {
                        min: 1,
                        max: crate::polygons::bevel::MAX_SEGMENTS,
                    },
                ),
                check("autoWeld", "Auto Weld"),
                distance("weldRange", "Weld Range"),
                check("falloffShift", "Falloff Shift"),
                check("falloffInset", "Falloff Inset"),
            ],
        )
        .with_groups(FRONT_SIDES),
    )
}

impl TypedOp for BevelOp {
    const VERSION: u32 = 2;

    fn validate(&self) -> Result<()> {
        crate::polygons::bevel::check_amounts(self.shift, self.inset, &self.options())
    }

    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        // UIC-117: keep Weld Range visible while Auto Weld is off.
        (key == "weldRange" && values["autoWeld"] != true)
            .then(|| "Enable Auto Weld to change Weld Range".into())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let o = self;
        let whole = ctx.chosen()?.is_empty();
        let faces = ctx.chosen_or_all()?;
        let options = self.options();
        // #43: the Falloff below weighs the shift and inset, as the tool's.
        let weights = ctx.point_weights();
        let bevel = |group: bool| {
            crate::bevel_geometry_applied(
                ctx.input,
                &faces,
                o.shift,
                o.inset,
                group,
                &options,
                weights.as_deref(),
                None,
            )
        };
        let r = match bevel(o.group) {
            Ok(r) => r,
            // A whole closed mesh has no region edge to group by; bevel
            // each polygon instead (MOQ-11, provisional).
            Err(_) if whole && o.group => bevel(false)?,
            // GitHub #25/#29: a rule or random selection often picks
            // regions a grouped bevel can't take in one go (islands
            // touching at a corner, a whole closed part). Bevel each
            // region on its own instead of failing (MOQ-31, provisional).
            Err(e) if o.group => {
                match bevel_by_region(ctx.input, &faces, o, &options, weights.as_deref()) {
                    Some(r) => r,
                    None => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
        Ok(front_and_sides(ctx, r.mesh, &r.selected))
    }
}

/// Polygon Bevel with Group Polygons on, one edge-connected region at a
/// time (MOQ-31): each region is bevelled as a group, and a region a
/// grouped bevel refuses (a whole closed part, a pinched outline) is
/// bevelled polygon by polygon. Bevel keeps the input's polygon numbers
/// and adds the new polygons after them, so the regions still to go keep
/// their numbers; `None` when that doesn't hold or a region still fails.
fn bevel_by_region(
    input: &Mesh,
    faces: &[u32],
    o: &BevelOp,
    options: &crate::BevelOptions,
    weights: Option<&[f64]>,
) -> Option<crate::BevelResult> {
    let regions = edge_connected_regions(input, faces);
    let mut mesh = input.clone();
    let mut fronts = Vec::new();
    for region in regions {
        // Bevel keeps the input's points first, so the weights still line
        // up with them; points an earlier region added get full weight.
        let run = |m: &Mesh, group: bool| {
            let w = weights.map(|w| {
                let mut w = w.to_vec();
                w.resize(m.vertices.len(), 1.);
                w
            });
            crate::bevel_geometry_applied(
                m,
                &region,
                o.shift,
                o.inset,
                group,
                options,
                w.as_deref(),
                None,
            )
        };
        let r = run(&mesh, true).or_else(|_| run(&mesh, false)).ok()?;
        let mut kept = r.selected.clone();
        kept.sort_unstable();
        let mut want = region.clone();
        want.sort_unstable();
        if kept != want || r.mesh.faces.len() < mesh.faces.len() {
            return None;
        }
        fronts.extend(r.selected);
        mesh = r.mesh;
    }
    Some(crate::BevelResult {
        mesh,
        selected: fronts,
    })
}

/// `faces` split into groups joined by shared edges, each in `faces`'
/// order.
fn edge_connected_regions(mesh: &Mesh, faces: &[u32]) -> Vec<Vec<u32>> {
    use std::collections::HashMap;
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, &f) in faces.iter().enumerate() {
        let v = &mesh.faces[f as usize].vertices;
        for c in 0..v.len() {
            let (a, b) = (v[c], v[(c + 1) % v.len()]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    // Union-find over positions in `faces`.
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for users in by_edge.values() {
        for w in users.windows(2) {
            let (a, b) = (root(&mut parent, w[0]), root(&mut parent, w[1]));
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: HashMap<usize, Vec<u32>> = HashMap::new();
    for (i, &f) in faces.iter().enumerate() {
        let r = root(&mut parent, i);
        if !groups.contains_key(&r) {
            order.push(r);
        }
        groups.entry(r).or_default().push(f);
    }
    order
        .into_iter()
        .filter_map(|r| groups.remove(&r))
        .collect()
}
