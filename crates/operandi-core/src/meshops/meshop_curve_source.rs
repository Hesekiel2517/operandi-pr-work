//! The Curve Item of the curve deformers (Spline Deformer, Bezier
//! Deformer, Curve Constraint; deformer sources step 5) as commands, so
//! scripts and the test bridge can set, clear and read it:
//! `operandi.curveDeformer.setCurve`, `.clearCurve` and `.query`. Setting
//! it is the same one undo step as picking it in Properties (UIC-224).
use crate::mesh_stack::OpStatus;
use crate::mesh_stack_editor::OpRef;
use crate::meshop_bezier_deformer::BEZIER_DEFORMER_ID;
use crate::meshop_curve_constraint::CURVE_CONSTRAINT_ID;
use crate::meshop_curve_deform_common::curves_of;
use crate::meshop_spline_deformer::SPLINE_DEFORMER_ID;
use crate::{Command, CurveKind, Editor, Result, Scene};
use serde_json::{Map, Value, json};

type Args = Map<String, Value>;

/// The op types that take a Curve Item.
pub const CURVE_DEFORMERS: [&str; 3] =
    [BEZIER_DEFORMER_ID, CURVE_CONSTRAINT_ID, SPLINE_DEFORMER_ID];

/// The `deformer` argument (op:<item>:<op>), else the selected op row.
fn op_arg(e: &Editor, a: &Args) -> Result<OpRef> {
    match a.get("deformer") {
        None | Some(Value::Null) => match e.meshop_row {
            Some(crate::mesh_stack_editor::OpRow { item, op: Some(op) }) => Ok(OpRef { item, op }),
            _ => Err("Select a curve deformer step first".into()),
        },
        Some(v) => v
            .as_str()
            .and_then(OpRef::parse)
            .ok_or_else(|| "deformer must be an op, written op:<item>:<op>".into()),
    }
}

/// Checks that `op` is a curve deformer step.
fn check_op(scene: &Scene, op: OpRef) -> Result<()> {
    let row = scene
        .item(op.item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == op.op))
        .ok_or("The mesh operation is gone")?;
    if !CURVE_DEFORMERS.contains(&row.kind.type_id()) {
        return Err(
            "Only a Spline Deformer, Bezier Deformer or Curve Constraint takes a Curve Item".into(),
        );
    }
    Ok(())
}

/// The Curve Item value `curve` may become for step `op`: a mesh item
/// other than the deformed one (0 clears it).
pub fn check_curve(scene: &Scene, op: OpRef, curve: u64) -> Result<()> {
    if curve == 0 {
        return Ok(());
    }
    if curve == op.item {
        return Err(
            "The Curve Item must be another item: leave it at (none) to use the mesh's own curves"
                .into(),
        );
    }
    let it = scene
        .item(curve)
        .ok_or_else(|| format!("No item {curve}"))?;
    if !it.is_mesh() {
        return Err(format!(
            "{} isn't a mesh item, so it has no curves",
            it.name
        ));
    }
    Ok(())
}

fn set(op: OpRef, curve: u64) -> Command {
    let mut values = Map::new();
    values.insert("curveItem".into(), curve.into());
    Command::MeshOpSet { op, values }
}

/// The handler for `operandi.curveDeformer.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.curveDeformer.setCurve" => {
            let op = op_arg(e, a)?;
            check_op(&e.scene, op)?;
            let curve = crate::muscle_commands::id_arg(a, "curve")?
                .ok_or("curve is the curve item's id (0 to clear it)")?;
            check_curve(&e.scene, op, curve)?;
            Ok(Some(set(op, curve)))
        }
        "operandi.curveDeformer.clearCurve" => {
            let op = op_arg(e, a)?;
            check_op(&e.scene, op)?;
            Ok(Some(set(op, 0)))
        }
        "operandi.curveDeformer.query" => Ok(None),
        _ => Err(format!("Unknown curve deformer command {name}")),
    }
}

/// `operandi.curveDeformer.query`: every curve deformer step with where
/// its curve comes from, as JSON.
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<String>> {
    if name != "operandi.curveDeformer.query" {
        return None;
    }
    Some((|| {
        let only = crate::muscle_commands::id_arg(a, "item")?;
        let shown = e.evaluated(crate::evaluate::Purpose::Final);
        let mut steps = Vec::new();
        for item in &e.scene.items {
            if only.is_some_and(|o| o != item.id) {
                continue;
            }
            let Some(stack) = item.mesh_stack.as_ref() else {
                continue;
            };
            let statuses = e
                .mesh_stack
                .current(&e.scene, item)
                .map(|r| r.statuses)
                .unwrap_or_default();
            for (n, op) in stack.ops.iter().enumerate() {
                let type_id = op.kind.type_id();
                if !CURVE_DEFORMERS.contains(&type_id) {
                    continue;
                }
                let values = op.kind.values();
                let curve = values["curveItem"].as_u64().unwrap_or(0);
                let mut row = json!({
                    "item": item.id,
                    "name": item.name,
                    "op": op.id,
                    "deformer": OpRef { item: item.id, op: op.id }.text(),
                    "type": type_id,
                    "curveItem": curve,
                    "index": values["index"],
                    "source": if curve == 0 { "own" } else { "item" },
                });
                if curve != 0 {
                    match shown.item(curve).filter(|i| i.is_mesh()) {
                        Some(c) => {
                            let bezier_only = type_id == BEZIER_DEFORMER_ID;
                            let keep = |k: CurveKind| !bezier_only || k == CurveKind::Bezier;
                            row["curveItemName"] = c.name.clone().into();
                            row["curves"] = curves_of(&c.mesh, keep).len().into();
                        }
                        None => row["source"] = "missing".into(),
                    }
                }
                match statuses.get(n) {
                    Some(OpStatus::Failed(why)) => row["problem"] = why.clone().into(),
                    Some(OpStatus::Noted(notes)) => {
                        if let Some(n) = notes.iter().find(|n| n.problem) {
                            row["problem"] = n.text.clone().into();
                        }
                    }
                    _ => {}
                }
                steps.push(row);
            }
        }
        Ok(json!({ "steps": steps }).to_string())
    })())
}
