//! Curve Constraint as a Mesh Stack deformer
//! (`deform.curveConstraint.item`, Operandi's own id; SPLINE-BEZIER.md,
//! SPB-60..67): pulls each point toward the nearest spot of a curve, by
//! Strength. Threshold is how near a point must be; with Falloff Threshold
//! the pull fades out toward it.
//!
//! Ours: Threshold 0 pulls every point; the curve's own points don't move;
//! with no curves the step passes the mesh through; the curve has the shape
//! our curves are drawn with (SPB-67); the reference's two editable
//! gradients are left out, the threshold's has its starting shape (SPB-62).
//!
//! Curve Item (deformer sources step 5): another mesh item's curves, as
//! on the Spline Deformer; 0 keeps the mesh's own, and older scenes load
//! as 0. A step from before Falloff Threshold loads with it off, and keeps
//! measuring in the mesh's own space (`world`).
use crate::mesh_stack_builtin::{count, distance};
use crate::meshop_curve_deform_common::{CurvePath, pick, source};
use crate::meshop_deformer_common::{FOLDER, deform_points, strength};
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{CurveKind, Mesh, Result, Scene};
use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const CURVE_CONSTRAINT_ID: &str = "deform.curveConstraint.item";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CurveConstraintOp {
    /// The mesh item whose curves it pulls onto; 0 = the mesh's own.
    /// Scenes saved before it read as 0.
    #[serde(default)]
    pub curve_item: u64,
    pub index: u32,
    /// The Threshold (SPB-61), in meters.
    pub radius: f64,
    /// Fades the pull out toward the Threshold (SPB-62).
    #[serde(default)]
    pub falloff: bool,
    /// The same shift the other way (SPB-64).
    #[serde(default)]
    pub invert: bool,
    /// Every curve, one after the other (SPB-65).
    #[serde(default)]
    pub all_curves: bool,
    /// Nearest and Threshold are measured in the world (SPB-60).
    #[serde(default)]
    pub world: bool,
    pub strength: f64,
}

/// Whether a scene holds a Curve Constraint with the newer settings
/// (`scene-features/curve_constraint_falloff.feature`).
pub(crate) fn has_curve_constraint(scene: &Scene) -> bool {
    (scene.items.iter())
        .filter_map(|item| item.mesh_stack.as_ref())
        .flat_map(|stack| &stack.ops)
        .any(|op| op.kind.type_id() == CURVE_CONSTRAINT_ID)
}
impl Default for CurveConstraintOp {
    fn default() -> Self {
        Self {
            curve_item: 0,
            index: 0,
            radius: 0.,
            falloff: false,
            invert: false,
            all_curves: false,
            world: true,
            strength: 1.,
        }
    }
}
impl CurveConstraintOp {
    /// Where `p` goes with one curve, all in the same space (SPB-60).
    fn pulled(&self, path: &CurvePath, p: DVec3) -> DVec3 {
        let by = path.nearest(p) - p;
        let weight = if self.radius <= 0. {
            1.
        } else {
            let u = by.length() / self.radius;
            match self.falloff {
                _ if u > 1. => 0.,
                true => 1. - 3. * u * u + 2. * u * u * u,
                false => 1.,
            }
        };
        if weight == 0. {
            return p;
        }
        p + by * if self.invert { -weight } else { weight }
    }
}

impl TypedOp for CurveConstraintOp {
    fn scene_reads(_: &serde_json::Value, scene: &Scene, item: u64) -> Vec<f64> {
        let world = scene.world_matrix(item);
        world.map_or_else(|_| Vec::new(), |m| m.to_cols_array().to_vec())
    }

    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        crate::mesh_stack_builtin::finite(&[self.radius], "Curve Constraint Threshold")?;
        if self.radius < 0. {
            return Err("Curve Constraint Threshold can't be below 0".into());
        }
        let what = "Curve Constraint";
        let Some(source) = source(ctx, self.curve_item, |_: CurveKind| true, what) else {
            return Ok(ctx.input.clone());
        };
        let picked = if self.all_curves {
            source.curves.clone()
        } else {
            pick(&source.curves, self.index, what)?
                .into_iter()
                .collect()
        };
        let world = match <&[f64; 16]>::try_from(ctx.reads) {
            Ok(m) if self.world => DMat4::from_cols_array(m),
            _ => DMat4::IDENTITY,
        };
        let back = world.inverse();
        if !back.is_finite() {
            return Err("The mesh item is squashed flat".into());
        }
        let paths: Vec<CurvePath> = (picked.into_iter())
            .filter_map(|f| CurvePath::of(&source.mesh, f))
            .map(|mut path| {
                for p in &mut path.points {
                    *p = world.transform_point3(*p);
                }
                path
            })
            .collect();
        deform_points(ctx, self.strength, |i, p| {
            if paths.is_empty() || source.fixed.contains(&(i as u32)) {
                return p;
            }
            let at = world.transform_point3(p);
            let to = paths.iter().fold(at, |at, path| self.pulled(path, at));
            if to == at {
                p
            } else {
                back.transform_point3(to)
            }
        })
    }
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    crate::meshops::meshop_deformer_influence::deformers(vec![Arc::new(
        Typed::<CurveConstraintOp>::new(
            CURVE_CONSTRAINT_ID,
            "Curve Constraint",
            FOLDER,
            true,
            vec![
                Field::new("curveItem", "Curve Item", FieldKind::Item),
                count("index", "Curve Index", 0, 100_000),
                Field::new("allCurves", "Use All Curves", FieldKind::Check),
                distance("radius", "Threshold"),
                Field::new("falloff", "Falloff Threshold", FieldKind::Check),
                Field::new("invert", "Invert", FieldKind::Check),
                Field::new("world", "World", FieldKind::Hidden),
                strength(),
            ],
        ),
    )])
}
