//! The Rename tab's commands (RENAME.md, REN-01..14).
use super::*;
use crate::Command;
use crate::command_exec::{opt_bool, opt_str, req_str};
use crate::scene_items::rename_tools::{MAX_NUMBER_LENGTH, NameChange, RenameEdit};
use serde_json::{Map, Value};

const LAYERS: JsonArg = jopt(
    "layers",
    "array of integers",
    "Shader Tree layers to rename as well as the selected items (Operandi's own argument).",
);
const TYPE: JsonArg = jopt(
    "type",
    "string",
    "What to rename: item, the default. File paths and vertex maps can't be renamed this way yet.",
);
const SUB_TYPE: JsonArg = jopt("subType", "string", "Accepted and not used.");

type Read = fn(&Map<String, Value>) -> crate::Result<NameChange>;

fn command(a: &Map<String, Value>, read: Read) -> crate::Result<Option<Command>> {
    if let Some(kind) = opt_str(a, "type")?
        && !kind.trim().is_empty()
        && !kind.trim().eq_ignore_ascii_case("item")
    {
        return Err(format!("{kind} can't be renamed this way yet; use item"));
    }
    let layers = match a.get("layers") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(ids)) => ids
            .iter()
            .map(|id| id.as_u64().ok_or("layers must be layer ids"))
            .collect::<std::result::Result<_, _>>()?,
        Some(_) => return Err("layers must be layer ids".into()),
    };
    let change = read(a)?;
    Ok(Some(Command::RenameTool(RenameEdit { change, layers })))
}

fn text(a: &Map<String, Value>, key: &str, default: &str) -> crate::Result<String> {
    Ok(opt_str(a, key)?.unwrap_or(default).to_owned())
}

fn whole(a: &Map<String, Value>, key: &str, default: i64) -> crate::Result<i64> {
    match a.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_i64()
            .ok_or_else(|| format!("{key} must be a whole number")),
    }
}

fn affix(a: &Map<String, Value>) -> crate::Result<NameChange> {
    let (text_, separator) = (req_str(a, "string")?.to_owned(), text(a, "separator", "")?);
    match opt_str(a, "prefixOrSuffix")?.unwrap_or("suffix") {
        k if k.eq_ignore_ascii_case("prefix") => Ok(NameChange::Prefix {
            text: text_,
            separator,
        }),
        k if k.eq_ignore_ascii_case("suffix") => Ok(NameChange::Suffix {
            text: text_,
            separator,
        }),
        _ => Err("prefixOrSuffix must be prefix or suffix".into()),
    }
}

fn strip(a: &Map<String, Value>) -> crate::Result<NameChange> {
    let start = match opt_str(a, "startOrEnd")?.unwrap_or("end") {
        k if k.eq_ignore_ascii_case("start") => true,
        k if k.eq_ignore_ascii_case("end") => false,
        _ => return Err("startOrEnd must be start or end".into()),
    };
    Ok(NameChange::Remove {
        start,
        count: whole(a, "count", 1)?,
    })
}

macro_rules! rename {
    ($name:literal, $help:literal, [$($arg:expr),*], $read:expr) => {
        script($name, Items, $help).undo().on_editor(
            $help,
            &[$($arg,)* TYPE, SUB_TYPE, LAYERS],
            |_, _, a| command(a, $read),
        )
    };
}

pub(super) const COMMANDS: &[Entry] = &[
    rename!(
        "rename.rename",
        "Gives every selected item a name; the second and later ones get (2), (3) and so on.",
        [jreq("name", "string", "The new name.")],
        |a| Ok(NameChange::To(req_str(a, "name")?.to_owned()))
    )
    .example("rename.rename Leg"),
    rename!(
        "rename.searchAndReplace",
        "Replaces a piece of text everywhere it occurs in the selected items' names.",
        [
            jreq("search", "string", "The text to look for, as typed; no patterns."),
            jopt("replace", "string", "What to put there; left out, the text is taken out."),
            jopt("ignoreCase", "boolean", "Capitals make no difference; default false.")
        ],
        |a| Ok(NameChange::Replace {
            search: req_str(a, "search")?.to_owned(),
            with: text(a, "replace", "")?,
            ignore_case: opt_bool(a, "ignoreCase")?.unwrap_or(false),
        })
    )
    .example("rename.searchAndReplace Left Right"),
    rename!(
        "rename.addNumericSuffix",
        "Adds a number to the end of the selected items' names, counting up in the order they were selected.",
        [
            jopt("separator", "string", "Goes before the number; default _."),
            jopt("startIndex", "signed integer", "The first number; default 0, and below 0 counts from 0."),
            jopt("minimumLength", "integer", "Shorter numbers get zeros in front, up to 64; default 1.")
        ],
        |a| Ok(NameChange::Number {
            separator: text(a, "separator", "_")?,
            start: whole(a, "startIndex", 0)?,
            length: whole(a, "minimumLength", 1)?.clamp(0, MAX_NUMBER_LENGTH as i64) as u32,
        })
    )
    .example("rename.addNumericSuffix _ 1 3"),
    rename!(
        "rename.addPrefixSuffix",
        "Adds text to the start or the end of the selected items' names.",
        [
            jreq("string", "string", "The text to add."),
            jopt("separator", "string", "Goes between the text and the name; default nothing."),
            jopt("prefixOrSuffix", "string", "prefix (the start) or suffix (the end, the default).")
        ],
        affix
    )
    .example("rename.addPrefixSuffix Old _ prefix"),
    rename!(
        "rename.stripCharacters",
        "Takes characters off the start or the end of the selected items' names; one always stays.",
        [
            jopt("startOrEnd", "string", "start or end (the default)."),
            jopt("count", "signed integer", "How many; default 1, and below 1 works like 1.")
        ],
        strip
    )
    .example("rename.stripCharacters end 2"),
    rename!(
        "rename.toLower",
        "Turns the selected items' names into lower case.",
        [],
        |_| Ok(NameChange::Lower)
    ),
    rename!(
        "rename.toUpper",
        "Turns the selected items' names into upper case.",
        [],
        |_| Ok(NameChange::Upper)
    ),
    rename!(
        "rename.removeWhitespace",
        "Takes every space out of the selected items' names.",
        [],
        |_| Ok(NameChange::RemoveWhitespace)
    ),
];
