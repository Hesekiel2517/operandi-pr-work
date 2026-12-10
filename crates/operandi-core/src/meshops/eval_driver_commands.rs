//! Command entry points for saved kit driver stacks and Schematic wiring.
use super::eval_driver_nodes::Port;
use super::eval_driver_records::{resolve, wire};
use super::eval_drivers::BatchId;
use crate::editor::kit_edit::{DriverStack, Edit, EditPlan};
use crate::{Command, Editor, Result};
use operandi_kit_api::identity::ItemId;
use serde_json::{Map, Value};
use std::sync::Arc;

type Args = Map<String, Value>;

pub fn run(editor: &mut Editor, name: &str, args: &Args) -> Result<Option<Command>> {
    let plan = match name {
        "operandi.kit.driverStack" => stack(args)?,
        "operandi.kit.driverWire" => wiring(editor, args)?,
        _ => return Ok(None),
    };
    Ok(Some(Command::KitEdit(Arc::new(plan))))
}

fn stack(args: &Args) -> Result<EditPlan> {
    let item = ItemId(integer(args, "item")?);
    let value = args.get("stack").ok_or("Missing driver stack")?;
    let drivers: DriverStack = match value {
        Value::String(text) => serde_json::from_str(text),
        value => serde_json::from_value(value.clone()),
    }
    .map_err(|problem| format!("Invalid kit driver stack: {problem}"))?;
    Ok(EditPlan {
        operations: vec![Edit::SetDrivers { item, drivers }],
    })
}

fn wiring(editor: &Editor, args: &Args) -> Result<EditPlan> {
    let from = batch(args, "source", "sourceSlot")?;
    let to = batch(args, "target", "targetSlot")?;
    let output = index(args, "output")?;
    let input = index(args, "input")?;
    let catalog = editor.eval.driver_catalog();
    let resolved = resolve(&editor.scene, &catalog)?;
    let nodes = resolved.schematic.nodes();
    let output_name = nodes
        .get(&from)
        .and_then(|node| node.outputs.get(output))
        .ok_or("Driver output is gone")?;
    let input_name = nodes
        .get(&to)
        .and_then(|node| node.inputs.get(input))
        .ok_or("Driver input is gone")?;
    wire(
        &editor.scene,
        &catalog,
        Port {
            node: from,
            name: output_name,
        },
        Port {
            node: to,
            name: input_name,
        },
    )
}

fn integer(args: &Args, key: &str) -> Result<u64> {
    args.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("Expected a non-negative integer for {key}"))
}

fn index(args: &Args, key: &str) -> Result<usize> {
    usize::try_from(integer(args, key)?).map_err(|_| format!("Index {key} is too large"))
}

fn batch(args: &Args, item: &str, slot: &str) -> Result<BatchId> {
    Ok(BatchId {
        item: integer(args, item)?,
        slot: index(args, slot)?,
    })
}
