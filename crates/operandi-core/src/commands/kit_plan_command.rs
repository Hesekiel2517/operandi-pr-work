//! Replay a resolved API 4 plan through the normal command registry.
use crate::command_registry::{Area, ArgType, Entry, Unit, arg, jreq, script};
use crate::editor::kit_edit::EditPlan;
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};
use std::sync::Arc;

pub(crate) const NAME: &str = "operandi.kit.edit";

pub(crate) const ENTRY: Entry = script(NAME, Area::Items, "Apply a resolved kit document edit as one undo step.")
    .args(&[arg("plan", ArgType::Json, Unit::None)])
    .on_editor(
        "Replay an owned kit edit plan on explicit item IDs. No running kit is required.",
        &[jreq("plan", "object", "Edit plan containing an operations array.")],
        parse,
    )
    .undo()
    .operandi()
    .example(
        r#"operandi.kit.edit plan:{{"operations":[{"kind":"attach","item":1,"package":"loom.profile","record":{"version":1,"data":{"gain":0.5}}}]}}"#,
    );

fn parse(_: &mut Editor, _: &str, args: &Map<String, Value>) -> Result<Option<Command>> {
    let plan = args.get("plan").ok_or("Kit Edit requires a plan")?;
    let plan = match plan {
        Value::String(text) => serde_json::from_str::<EditPlan>(text),
        other => EditPlan::deserialize(other),
    }
    .map_err(|error| format!("Kit edit plan: {error}"))?;
    Ok(Some(Command::KitEdit(Arc::new(plan))))
}

use serde::Deserialize;
