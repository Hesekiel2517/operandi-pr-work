//! Bend as a Mesh Stack deformer (`deform.bend.item`, Operandi's own id),
//! DI-10: curls the points into an arc with the Bend tool's kernel
//! (bend.rs). Along the Axis from the Center the bend builds up over
//! Length to the full Angle; points beyond carry on bent at the full
//! amount, and points behind the Center don't move. With Use Length off,
//! Radius sets the arc's radius instead, and the bend builds up over
//! Radius × Angle. With Angle at 0° nothing changes.
//!
//! Provisional (DI-Q1): the arc is the Bend tool's; it leans the way the
//! Bend tool starts for that spine (an Axis up Y curls toward +X, BH-Q10).
//! While Use Length is on, Radius is greyed and unused. The Center rows
//! stand in for the deformer's base until deformers become items.
use crate::bend::BendOptions;
use crate::mesh_stack_builtin::{check, choice, distance};
use crate::meshop_deformer_common::{FOLDER, axis_of, deform, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result};
use glam::{DMat3, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const BEND_ID: &str = "deform.bend.item";

/// Shorter lengths and radii than this count as none.
const MIN_LENGTH: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "BendSaved")]
pub struct BendOp {
    /// The direction the bend runs along: 0 X, 1 Y, 2 Z.
    pub axis: u32,
    /// Radians.
    pub angle: f64,
    pub use_length: bool,
    pub length: f64,
    pub radius: f64,
    pub center_x: f64,
    pub center_y: f64,
    pub center_z: f64,
    pub strength: f64,
}
impl Default for BendOp {
    fn default() -> Self {
        Self {
            axis: 1,
            angle: 0.,
            use_length: true,
            length: 1.,
            radius: 1.,
            center_x: 0.,
            center_y: 0.,
            center_z: 0.,
            strength: 1.,
        }
    }
}

/// Bend values as saved: this version's, or version 1's.
#[derive(Deserialize)]
#[serde(untagged)]
enum BendSaved {
    Now(BendNow),
    V1(BendV1),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BendNow {
    axis: u32,
    angle: f64,
    use_length: bool,
    length: f64,
    radius: f64,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    strength: f64,
}
/// Version 1: a Spine vector and the axis the bend turned around.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BendV1 {
    angle: f64,
    center_x: f64,
    center_y: f64,
    center_z: f64,
    spine_x: f64,
    spine_y: f64,
    spine_z: f64,
    #[allow(dead_code)]
    axis: u32,
    #[allow(dead_code)]
    both_sides: bool,
    strength: f64,
}
impl From<BendSaved> for BendOp {
    fn from(saved: BendSaved) -> Self {
        match saved {
            BendSaved::Now(n) => Self {
                axis: n.axis,
                angle: n.angle,
                use_length: n.use_length,
                length: n.length,
                radius: n.radius,
                center_x: n.center_x,
                center_y: n.center_y,
                center_z: n.center_z,
                strength: n.strength,
            },
            // Provisional: the Spine's longest direction becomes the Axis
            // and its length the Length. The old turn axis and Both Sides
            // have no row now, so the lean may change.
            BendSaved::V1(v) => {
                let spine = DVec3::new(v.spine_x, v.spine_y, v.spine_z);
                let a = spine.abs();
                let axis = if a.x >= a.y && a.x >= a.z {
                    0
                } else if a.y >= a.z {
                    1
                } else {
                    2
                };
                Self {
                    axis,
                    angle: v.angle,
                    length: if spine.length() > MIN_LENGTH {
                        spine.length()
                    } else {
                        1.
                    },
                    center_x: v.center_x,
                    center_y: v.center_y,
                    center_z: v.center_z,
                    strength: v.strength,
                    ..Self::default()
                }
            }
        }
    }
}

impl TypedOp for BendOp {
    const VERSION: u32 = 2;
    fn field_unavailable(key: &str, values: &serde_json::Value) -> Option<String> {
        (key == "radius" && values["useLength"].as_bool().unwrap_or(true))
            .then(|| "Radius follows Length while Use Length is on".into())
    }
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let along = axis_of(self.axis, "Bend")?;
        crate::mesh_stack_builtin::finite(
            &[
                self.angle,
                self.length,
                self.radius,
                self.center_x,
                self.center_y,
                self.center_z,
            ],
            "Bend values",
        )?;
        let range = if self.use_length {
            self.length
        } else {
            self.radius * self.angle.abs()
        };
        if self.use_length && self.length <= MIN_LENGTH {
            return Err("Bend Length must be more than 0".into());
        }
        if !self.use_length && self.radius <= MIN_LENGTH {
            return Err("Bend Radius must be more than 0".into());
        }
        if self.angle.abs() < 1e-12 || range <= MIN_LENGTH {
            return Ok(ctx.input.clone());
        }
        let spine = along * range;
        let o = BendOptions {
            angle: self.angle.to_degrees(),
            base: DVec3::new(self.center_x, self.center_y, self.center_z),
            spine,
            both_sides: false,
            axis: crate::bend::starting_axis(spine, DMat3::IDENTITY),
            deform_space: true,
        };
        let direction = o.direction(DMat3::IDENTITY);
        deform(ctx, self.strength, |p| o.bend_point(p, direction))
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(Typed::<BendOp>::new(
        BEND_ID,
        "Bend",
        FOLDER,
        false,
        vec![
            choice("axis", "Axis", &["X", "Y", "Z"]),
            Field::new("angle", "Angle", FieldKind::Angle),
            check("useLength", "Use Length"),
            distance("length", "Length"),
            distance("radius", "Radius"),
            distance("centerX", "Center X"),
            distance("centerY", "Center Y"),
            distance("centerZ", "Center Z"),
            strength(),
        ],
    ))])
}
