//! Notes on items for review rounds: an item's Notes (Properties >
//! Display > Add Notes, Modo's item notes: a title and up to nine lines,
//! shown in the viewport while the item is selected) hold the note, and a
//! `note.status` tag says whether it is `open` or `done`. People write
//! notes in the app to ask for changes; agents list the open ones, fix
//! the item, and mark them done.
//!
//! A note pinned to a spot is a Locator with the Notes, parented to the
//! item and placed at that spot (Modo's way): `note_set` with `at`
//! makes one, and `notes_list` gives every note's world position and the
//! item it is about.
use crate::bridge::Result;
use glam::DVec3;
use operandi_core::item_common::ItemCommonEdit;
use operandi_core::item_extras::{ExtraEdit, NOTE_LINES};
use operandi_core::{Command, Editor, Item, Scene};
use serde_json::{Map, Value, json};

/// The tag that holds a note's status.
pub const STATUS_TAG: &str = "note.status";
const STATUSES: [&str; 2] = ["open", "done"];

/// An item's note status: its `note.status` tag, else `open`; none
/// without Notes.
fn status(item: &Item) -> Option<&str> {
    item.common.extras.notes.as_ref()?;
    Some(
        item.common
            .extras
            .tags
            .iter()
            .find(|t| t.kind == STATUS_TAG)
            .map(|t| t.value.as_str())
            .filter(|s| STATUSES.contains(s))
            .unwrap_or("open"),
    )
}

/// `notes_list`: every item with Notes, open ones first.
pub fn notes_list(e: &Editor, args: &Map<String, Value>) -> Result<Value> {
    crate::commands::check_keys("notes_list", args, &["status"])?;
    let wanted = match args.get("status").and_then(Value::as_str) {
        None | Some("all") => None,
        Some(s) if STATUSES.contains(&s) => Some(s),
        Some(s) => return Err(format!("status is open, done or all, not {s}")),
    };
    let bounds = crate::item_bounds::world_bounds(e);
    let mut notes: Vec<(bool, Value)> = e
        .scene
        .items
        .iter()
        .filter_map(|i| {
            let s = status(i)?;
            if wanted.is_some_and(|w| w != s) {
                return None;
            }
            let n = i.common.extras.notes.as_ref()?;
            let pinned = i.is_plain_locator() && i.parent.is_some();
            // A pin is its spot; otherwise the middle of the item's
            // geometry, which can sit far from its origin.
            let middle = bounds
                .get(&i.id)
                .filter(|_| !pinned)
                .map(|b| (b.min + b.max) * 0.5);
            let position = middle
                .or_else(|| {
                    e.scene
                        .world_matrix(i.id)
                        .ok()
                        .map(|m| m.transform_point3(DVec3::ZERO))
                })
                .map(|p| json!([p.x, p.y, p.z]));
            Some((
                s != "open",
                json!({"item": i.id, "name": i.name, "parent": i.parent,
                       "about": if pinned { i.parent } else { Some(i.id) },
                       "pinned": pinned, "position": position,
                       "title": n.title, "lines": n.lines, "status": s}),
            ))
        })
        .collect();
    notes.sort_by_key(|(done, _)| *done);
    let open = notes.iter().filter(|(done, _)| !done).count();
    Ok(json!({"open": open, "notes": notes.into_iter().map(|(_, n)| n).collect::<Vec<_>>()}))
}

fn edit(e: &mut Editor, item: u64, edit: ExtraEdit) -> Result<()> {
    e.dispatch(Command::EditItemCommon {
        items: vec![item],
        edit: ItemCommonEdit::Extra(edit),
    })
}

fn set_status(e: &mut Editor, item: u64, value: Option<&str>) -> Result<()> {
    let has = e
        .scene
        .item(item)
        .is_some_and(|i| i.common.extras.tags.iter().any(|t| t.kind == STATUS_TAG));
    match value {
        Some(v) => edit(e, item, ExtraEdit::SetTag(STATUS_TAG.into(), v.into())),
        None if has => edit(e, item, ExtraEdit::RemoveTag(STATUS_TAG.into())),
        None => Ok(()),
    }
}

fn lines_arg(v: Option<&Value>) -> Result<Option<Vec<String>>> {
    let lines: Vec<String> = match v {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(text)) => text.lines().map(str::to_owned).collect(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|l| {
                l.as_str()
                    .map(str::to_owned)
                    .ok_or("lines are strings".to_string())
            })
            .collect::<Result<_>>()?,
        Some(_) => return Err("lines is a list of strings, or one text with line breaks".into()),
    };
    if lines.len() > NOTE_LINES {
        return Err(format!(
            "Notes hold {NOTE_LINES} lines, not {}; shorten the note",
            lines.len()
        ));
    }
    Ok(Some(lines))
}

fn vec3(v: &Value) -> Result<DVec3> {
    let a = v
        .as_array()
        .filter(|a| a.len() == 3)
        .ok_or("at is [x, y, z] in world space")?;
    let n = |k: usize| a[k].as_f64().ok_or("at is [x, y, z] in world space");
    Ok(DVec3::new(n(0)?, n(1)?, n(2)?))
}

fn ids(scene: &Scene) -> Vec<u64> {
    scene.items.iter().map(|i| i.id).collect()
}

/// A new Locator under `target`, at the world point `at`, named after it;
/// answers its id.
fn pin(e: &mut Editor, target: u64, at: &Value) -> Result<u64> {
    let at = vec3(at)?;
    let name = e
        .scene
        .item(target)
        .map(|i| i.name.clone())
        .unwrap_or_default();
    let before = ids(&e.scene);
    e.dispatch(Command::AddItem(
        operandi_core::item_list::AddItemKind::Locator,
    ))?;
    let pin = ids(&e.scene)
        .into_iter()
        .find(|i| !before.contains(i))
        .ok_or("Adding the note's locator failed")?;
    e.dispatch(Command::SetParent {
        item: pin,
        parent: Some(target),
        keep_position: false,
    })?;
    let local = e.scene.world_matrix(target)?.inverse().transform_point3(at);
    let mut transform = e
        .scene
        .item(pin)
        .ok_or("No note locator")?
        .transform
        .clone();
    transform.translation = local;
    e.dispatch(Command::ItemTransform {
        item: pin,
        transform,
    })?;
    e.scene.select_item(Some(pin));
    e.dispatch(Command::Rename(format!("Note: {name}")))?;
    Ok(pin)
}

/// `note_set`: write an item's note and/or its status, one undo step.
pub fn note_set(e: &mut Editor, args: &Map<String, Value>) -> Result<()> {
    crate::commands::check_keys(
        "note_set",
        args,
        &["item", "title", "lines", "status", "remove", "at"],
    )?;
    let id = args
        .get("item")
        .and_then(Value::as_u64)
        .ok_or("item is required: the item id the note is on")?;
    e.scene.item(id).ok_or_else(|| format!("No item {id}"))?;
    let start = e.history_mark();
    let id = match args.get("at").filter(|v| !v.is_null()) {
        None => id,
        Some(at) => {
            if args.get("remove").is_some() {
                return Err("remove and at don't go together".into());
            }
            pin(e, id, at)?
        }
    };
    let had = e.scene.item(id).and_then(|i| i.common.extras.notes.clone());
    if args.get("remove").and_then(Value::as_bool) == Some(true) {
        if had.is_some() {
            edit(e, id, ExtraEdit::Notes(false))?;
        }
        set_status(e, id, None)?;
        crate::properties::fold_steps(e, start, "Note");
        return Ok(());
    }
    let title = match args.get("title") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return Err("title is a string".into()),
    };
    let lines = lines_arg(args.get("lines"))?;
    let new_status = match args.get("status") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if STATUSES.contains(&s.as_str()) => Some(s.clone()),
        Some(_) => return Err("status is open or done".into()),
    };
    if title.is_none() && lines.is_none() && new_status.is_none() {
        return Err("Give title, lines, status or remove".into());
    }
    if had.is_none() && title.is_none() && lines.is_none() {
        return Err(format!(
            "Item {id} has no notes to set a status on; give a title or lines"
        ));
    }
    if had.is_none() {
        edit(e, id, ExtraEdit::Notes(true))?;
    }
    if let Some(t) = title {
        edit(e, id, ExtraEdit::NotesTitle(t))?;
    }
    if let Some(lines) = lines {
        for k in 0..NOTE_LINES {
            let line = lines.get(k).cloned().unwrap_or_default();
            let old = had
                .as_ref()
                .and_then(|n| n.lines.get(k))
                .cloned()
                .unwrap_or_default();
            if line != old {
                edit(e, id, ExtraEdit::NoteLine(k, line))?;
            }
        }
    }
    // A note written without a status (re)opens it.
    let status = new_status.unwrap_or_else(|| "open".into());
    set_status(e, id, Some(&status))?;
    crate::properties::fold_steps(e, start, "Note");
    Ok(())
}

/// `notes_clear`: once the done notes are reviewed, delete their pins
/// and take the Notes off other items, one undo step.
pub fn notes_clear(e: &mut Editor, args: &Map<String, Value>) -> Result<()> {
    crate::commands::check_keys("notes_clear", args, &[])?;
    let done: Vec<(u64, bool)> = e
        .scene
        .items
        .iter()
        .filter(|i| status(i) == Some("done"))
        .map(|i| (i.id, i.is_plain_locator() && i.parent.is_some()))
        .collect();
    if done.is_empty() {
        return Err("No done notes to clear".into());
    }
    let start = e.history_mark();
    let pins: Vec<u64> = done
        .iter()
        .filter(|(_, pin)| *pin)
        .map(|(id, _)| *id)
        .collect();
    if !pins.is_empty() {
        e.dispatch(Command::DeleteGivenItems {
            items: pins,
            children: operandi_core::item_delete::ChildrenOnDelete::MoveToRoot,
        })?;
    }
    for (id, _) in done.iter().filter(|(_, pin)| !pin) {
        edit(e, *id, ExtraEdit::Notes(false))?;
        set_status(e, *id, None)?;
    }
    crate::properties::fold_steps(e, start, "Clear Done Notes");
    Ok(())
}

/// The tools' definitions.
pub fn definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "notes_list",
            "description": "Notes on items, open ones first. An item's Notes (Properties > Display > Add Notes: a title and up to nine lines, shown in the viewport while the item is selected) are its note; its note.status tag says open or done (notes without one are open). People write notes in the app to ask for changes: fix the item, then mark the note done with note_set. A note pinned to a spot is a Locator under the item it is about (note_set with at makes one). Each note gives item (the item holding the Notes), about (the item the note is about: a pin's parent, else the item itself), pinned, position (world [x, y, z]: the pin's spot, else the middle of the item's geometry, or its origin when it has none), name, parent, title, lines and status; open counts the open ones.",
            "inputSchema": {"type": "object", "properties": {
                "status": {"enum": ["open", "done", "all"], "description": "Which notes (default all)."}
            }, "additionalProperties": false}
        }),
        json!({
            "name": "notes_clear",
            "description": "Clear every done note, one undo step: pinned notes' Locators are deleted, other items lose their Notes and status. Meant for after a person has reviewed the done notes; agents mark notes done with note_set and leave clearing to them.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        }),
        json!({
            "name": "note_set",
            "description": "Write an item's Notes (title and up to nine lines) and/or their status, one undo step. Writing a title or lines without a status (re)opens the note; status alone marks it open or done; remove:true removes the Notes and the status. lines replaces all lines: a list, or one text with line breaks. To answer a note, keep its lines and add yours. With at (world [x, y, z], e.g. a point on the surface) the note is pinned there: a new Locator named \"Note: <item>\" under item, at that spot, holds it, and becomes the selected item (its id is selection.item in the answer).",
            "inputSchema": {"type": "object", "properties": {
                "item": {"type": "integer", "description": "The item the note is on."},
                "title": {"type": "string"},
                "lines": {"description": "Up to nine lines: a list of strings, or one text with line breaks.", "anyOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}, "maxItems": 9}]},
                "status": {"enum": ["open", "done"]},
                "remove": {"type": "boolean"},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Pin a new note at this world point, on a Locator under item."}
            }, "required": ["item"], "additionalProperties": false}
        }),
    ]
}
