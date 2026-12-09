//! Headless arguments for edits made in the Instancer Properties panels.
use crate::{Command, Editor, Result};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

pub(crate) fn command(
    _: &mut Editor,
    name: &str,
    args: &Map<String, Value>,
) -> Result<Option<Command>> {
    let item = crate::command_exec::opt_u64(args, "item")?.ok_or("item is required")?;
    Ok(Some(match name {
        "operandi.generator.set" => Command::SetGenerator {
            item,
            settings: settings(args)?,
        },
        "operandi.pushApart.set" => Command::SetPushApart {
            item,
            settings: settings(args)?,
        },
        "operandi.replicator.set" => Command::SetReplicator {
            item,
            settings: settings(args)?,
        },
        "operandi.replicator.detach" => Command::DetachInstances {
            item,
            ids: serde_json::from_value(args.get("ids").ok_or("ids is required")?.clone())
                .map_err(|err| format!("ids: {err}"))?,
        },
        _ => return Err(format!("Unknown Instancer command {name}")),
    }))
}

fn settings<T: DeserializeOwned>(args: &Map<String, Value>) -> Result<Box<T>> {
    let value = args.get("settings").ok_or("settings is required")?;
    match value {
        // The typed command line passes its grouped JSON argument as text.
        Value::String(text) => serde_json::from_str(text),
        value => serde_json::from_value(value.clone()),
    }
    .map_err(|err| format!("settings: {err}"))
}
