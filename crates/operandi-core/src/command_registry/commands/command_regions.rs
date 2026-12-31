//! The Controls tab's commands (CONTROLS.md, CTL-01..19).
use super::*;
use crate::Command;
use crate::command_exec::{opt_str, req_str};
use crate::command_regions::{COLOR, CommandRegion, RegionEdit, RegionSelect};
use serde_json::{Map, Value};

const MODES: ArgType = ArgType::Choice(&["set", "add", "remove", "toggle"]);

fn edit(edit: RegionEdit) -> crate::Result<Option<Command>> {
    Ok(Some(Command::CommandRegion(edit)))
}

fn mode(a: &Map<String, Value>) -> crate::Result<RegionSelect> {
    let word = opt_str(a, "mode")?.unwrap_or("set").to_ascii_lowercase();
    Ok(match word.as_str() {
        "set" => RegionSelect::Set,
        "add" => RegionSelect::Add,
        "remove" => RegionSelect::Remove,
        "toggle" => RegionSelect::Toggle,
        _ => return Err("mode must be set, add, remove or toggle".into()),
    })
}

/// An item id, or none.
fn item(a: &Map<String, Value>, key: &str) -> crate::Result<Option<u64>> {
    match a.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if matches!(s.trim(), "" | "none" | "None") => Ok(None),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .map(Some)
            .ok_or_else(|| format!("{key} must be an item id or none")),
    }
}

/// Three numbers from 0 to 1, as a list or as text ("0.5 1 0.5").
fn color(a: &Map<String, Value>) -> crate::Result<Option<[f32; 3]>> {
    let numbers: Vec<f64> = match a.get("color") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(v)) => v.iter().filter_map(Value::as_f64).collect(),
        Some(Value::String(s)) => s
            .split([' ', ','])
            .filter_map(|n| n.trim().parse().ok())
            .collect(),
        Some(_) => Vec::new(),
    };
    match numbers[..] {
        [r, g, b] => Ok(Some([r as f32, g as f32, b as f32])),
        _ => Err("color must be three numbers, red, green and blue".into()),
    }
}

const NAME: JsonArg = jreq("name", "string", "The region's name.");
const MODE: JsonArg = jopt("mode", "string", "set (default), add, remove or toggle.");

pub(super) const COMMANDS: &[Entry] = &[
    script("poly.pcrAssign", Modeling, "Makes the selected polygons a command region: a click on them in Items mode selects an item and runs a command. Bare opens the dialog.")
        .undo()
        .on_editor(
            "Make the selected polygons a command region, out of any other region they were in. Give it an item, a command or both. The command can be anything Undo takes back, a tool or a view change.",
            &[
                NAME,
                jopt("selItem", "string", "The item a click selects, by id."),
                jopt("cmd", "string", "The command line a click runs."),
                jopt("color", "string", "Red, green and blue from 0 to 1; default 0.5 1 0.5."),
            ],
            |_, _, a| {
                edit(RegionEdit::Assign(CommandRegion {
                    name: req_str(a, "name")?.to_owned(),
                    item: item(a, "selItem")?,
                    command: opt_str(a, "cmd")?.unwrap_or_default().to_owned(),
                    color: color(a)?.unwrap_or(COLOR),
                }))
            },
        )
        .args(&[
            opt("name", TEXT, N, None),
            opt("selItem", TEXT, N, None),
            opt("cmd", TEXT, N, None),
            opt("color", TEXT, N, None),
        ])
        .example("poly.pcrAssign Hand cmd:Rotate"),
    script("poly.pcrName", Modeling, "Renames the command region the selected polygons are in.")
        .undo()
        .on_editor(
            "Rename the command region the selected polygons are in; its other polygons go along.",
            &[NAME],
            |_, _, a| edit(RegionEdit::Rename(req_str(a, "name")?.to_owned())),
        )
        .args(&[arg("name", TEXT, N)])
        .example("poly.pcrName Hand"),
    script("poly.pcrItemToSelect", Modeling, "Sets the item a click on the selected polygons' command region selects.")
        .undo()
        .on_editor(
            "Set the item a click on the command region of the selected polygons selects.",
            &[jreq("item", "string", "The item's id, or none.")],
            |_, _, a| edit(RegionEdit::Item(item(a, "item")?)),
        )
        .args(&[arg("item", TEXT, N)])
        .example("poly.pcrItemToSelect none"),
    script("poly.pcrCommand", Modeling, "Sets the command a click on the selected polygons' command region runs.")
        .undo()
        .on_editor(
            "Set the command line a click on the command region of the selected polygons runs; empty for none.",
            &[jreq("cmd", "string", "The command line: anything Undo takes back, a tool or a view change.")],
            |_, _, a| edit(RegionEdit::Command(req_str(a, "cmd")?.to_owned())),
        )
        .args(&[arg("cmd", TEXT, N)])
        .example("poly.pcrCommand Rotate"),
    script("poly.pcrColor", Modeling, "Sets the color of the selected polygons' command region.")
        .undo()
        .on_editor(
            "Set the color the command region of the selected polygons lights up in.",
            &[jreq("color", "string", "Red, green and blue from 0 to 1.")],
            |_, _, a| edit(RegionEdit::Color(color(a)?.unwrap_or(COLOR))),
        )
        .args(&[arg("color", TEXT, N)])
        .example("poly.pcrColor {1 0.5 0}"),
    script("poly.pcrAdd", Modeling, "The selected polygons join the command region some of them are in.")
        .undo()
        .on_editor(
            "Add the selected polygons to the command region some of them are in already.",
            &[],
            |_, _, _| edit(RegionEdit::Join),
        ),
    script("poly.pcrClear", Modeling, "Takes the selected polygons out of their command region.")
        .undo()
        .on_editor(
            "Take the selected polygons out of their command region. A region without polygons goes.",
            &[],
            |_, _, _| edit(RegionEdit::Clear),
        ),
    script("item.pcrClear", Modeling, "Takes the named command region off all its polygons.")
        .undo()
        .on_editor(
            "Take the named command region off all its polygons, on every selected mesh.",
            &[NAME],
            |_, _, a| edit(RegionEdit::ClearNamed(req_str(a, "name")?.to_owned())),
        )
        .args(&[arg("name", TEXT, N)])
        .example("item.pcrClear Hand"),
    script("poly.pcrSelect", Selection, "Selects the whole command regions the selected polygons are in.")
        .undo()
        .on_editor(
            "Select by the command regions the selected polygons are in: set leaves only them, add grows, remove takes them out, toggle turns each of their polygons on or off.",
            &[MODE],
            |_, _, a| edit(RegionEdit::Select(mode(a)?)),
        )
        .args(&[opt("mode", MODES, N, Some("set"))])
        .example("poly.pcrSelect add"),
    script("item.pcrSelect", Selection, "Selects the polygons of the named command region.")
        .undo()
        .on_editor(
            "Select the polygons of the named command region on every selected mesh, in Polygon mode.",
            &[NAME, MODE],
            |_, _, a| edit(RegionEdit::SelectNamed(req_str(a, "name")?.to_owned(), mode(a)?)),
        )
        .args(&[arg("name", TEXT, N), opt("mode", MODES, N, Some("set"))])
        .example("item.pcrSelect Hand"),
    script("cmdRegions.disable", View, "Turns command regions off, so a click on one is an ordinary click; bare turns them off, disable:false on.")
        .args(&[opt("disable", BOOL, N, None)])
        .example("cmdRegions.disable false")
        .ui(),
    script("gesture.enable", View, "The Command Region tool: on, a click on a region does only what the region does; off, the ordinary click follows. Bare toggles.")
        .args(&[opt("state", BOOL, N, None)])
        .example("gesture.enable true")
        .ui(),
];
