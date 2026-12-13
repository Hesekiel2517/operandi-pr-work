//! Pin Note (local trial, not reviewed): click on an item's surface to
//! leave a note there for a person or an agent. The note is a Locator
//! named "Note: <item>" under the clicked item, at the clicked point, with
//! Notes on (Display tab) and a `note.status` tag of `open`; it then is
//! the selected item, so its Notes title is ready to type in Properties.
//! Clear Done Notes deletes the pins whose status is `done` and takes the
//! Notes off other done items, one undo step. The MCP tools
//! (`notes_list`, `note_set`, `notes_clear`) read and write the same.
use crate::*;
use operandi_core::item_common::ItemCommonEdit;
use operandi_core::item_extras::ExtraEdit;

/// The tag that holds a note's status (as the MCP notes tools).
const STATUS_TAG: &str = "note.status";

thread_local! {
    /// Waiting for the click that places a note.
    static ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the next primary click in a 3D view pins a note.
pub(crate) fn armed() -> bool {
    ARMED.with(std::cell::Cell::get)
}

fn set_armed(on: bool) {
    ARMED.with(|a| a.set(on));
}

impl Operandi {
    /// Pin Note…: the next click on an item's surface pins a note there.
    pub(crate) fn arm_pin_note(&mut self) {
        set_armed(true);
        self.status = "Pin Note: click on an item's surface".into();
    }

    /// The click: pins a note on the surface under `pos`, if any.
    pub(crate) fn pin_note_press(&mut self, pos: Pos2) {
        set_armed(false);
        let Some((target, point)) = self.surface_under(pos) else {
            self.status =
                "Pin Note: no surface under the pointer; try again from the button".into();
            return;
        };
        let mark = self.editor.history_mark();
        let pinned = self.pin_note_at(target, point);
        operandi_core::command_exec::fold_steps(&mut self.editor, mark, "Pin Note");
        self.status = match pinned {
            Some(_) => "Note pinned: type its title in Properties > Display > Notes".into(),
            None => "Pin Note failed".into(),
        };
    }

    /// The item and world point under a main-window point.
    fn surface_under(&self, pos: Pos2) -> Option<(u64, glam::DVec3)> {
        let point = self.drop_point(pos)?;
        let (item, _) = self.drop_hit(pos)?;
        Some((item, point))
    }

    /// Adds the note Locator under `target` at `point`; answers its id.
    fn pin_note_at(&mut self, target: u64, point: glam::DVec3) -> Option<u64> {
        let name = self.editor.scene.item(target)?.name.clone();
        let before: Vec<u64> = self.editor.scene.items.iter().map(|i| i.id).collect();
        self.run_ok(Command::AddItem(
            operandi_core::item_list::AddItemKind::Locator,
        ));
        let pin = self
            .editor
            .scene
            .items
            .iter()
            .map(|i| i.id)
            .find(|i| !before.contains(i))?;
        self.run_ok(Command::SetParent {
            item: pin,
            parent: Some(target),
            keep_position: false,
        });
        let local = self
            .editor
            .scene
            .world_matrix(target)
            .ok()?
            .inverse()
            .transform_point3(point);
        let mut transform = self.editor.scene.item(pin)?.transform.clone();
        transform.translation = local;
        self.run_ok(Command::ItemTransform {
            item: pin,
            transform,
        });
        self.editor.scene.select_item(Some(pin));
        self.run_ok(Command::Rename(format!("Note: {name}")));
        for edit in [
            ExtraEdit::Notes(true),
            ExtraEdit::SetTag(STATUS_TAG.into(), "open".into()),
        ] {
            self.run_ok(Command::EditItemCommon {
                items: vec![pin],
                edit: ItemCommonEdit::Extra(edit),
            });
        }
        Some(pin)
    }

    /// Clear Done Notes: deletes done pins, takes Notes off other done
    /// items; one undo step.
    pub(crate) fn clear_done_notes(&mut self) {
        let done: Vec<(u64, bool)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| {
                i.common.extras.notes.is_some()
                    && i.common
                        .extras
                        .tags
                        .iter()
                        .any(|t| t.kind == STATUS_TAG && t.value == "done")
            })
            .map(|i| (i.id, i.is_plain_locator() && i.parent.is_some()))
            .collect();
        if done.is_empty() {
            self.status = "No done notes to clear".into();
            return;
        }
        let mark = self.editor.history_mark();
        let pins: Vec<u64> = done.iter().filter(|(_, p)| *p).map(|(id, _)| *id).collect();
        if !pins.is_empty() {
            self.run_ok(Command::DeleteGivenItems {
                items: pins,
                children: operandi_core::item_delete::ChildrenOnDelete::MoveToRoot,
            });
        }
        for (id, _) in done.iter().filter(|(_, p)| !p) {
            for edit in [
                ExtraEdit::Notes(false),
                ExtraEdit::RemoveTag(STATUS_TAG.into()),
            ] {
                self.run_ok(Command::EditItemCommon {
                    items: vec![*id],
                    edit: ItemCommonEdit::Extra(edit),
                });
            }
        }
        operandi_core::command_exec::fold_steps(&mut self.editor, mark, "Clear Done Notes");
        self.status = format!("Cleared {} done notes", done.len());
    }

    /// The Notes status row and the Pin Note / Clear buttons, under the
    /// Notes rows in the Display tab.
    pub(crate) fn note_status_rows(&mut self, ui: &mut Ui, item: u64, has_notes: bool) {
        if has_notes {
            let done = self.editor.scene.item(item).is_some_and(|i| {
                i.common
                    .extras
                    .tags
                    .iter()
                    .any(|t| t.kind == STATUS_TAG && t.value == "done")
            });
            let mut on = done;
            if crate::option_row::check(ui, "Done", &mut on).changed() {
                let value = if on { "done" } else { "open" };
                self.run_ok(Command::EditItemCommon {
                    items: vec![item],
                    edit: ItemCommonEdit::Extra(ExtraEdit::SetTag(STATUS_TAG.into(), value.into())),
                });
            }
        }
        ui.horizontal(|ui| {
            if ui
                .button("Pin Note…")
                .on_hover_text("Click on an item's surface to leave a note there")
                .clicked()
            {
                self.arm_pin_note();
            }
            if ui
                .button("Clear Done Notes")
                .on_hover_text("Delete done note pins and remove done notes")
                .clicked()
            {
                self.clear_done_notes();
            }
        });
    }
}
