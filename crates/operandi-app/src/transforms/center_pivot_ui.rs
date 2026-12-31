//! Setup's Position and Rotation dialogs (CP-43, UIC-80..99).
use super::set_position_dialog::PositionDialog;
use crate::*;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Position,
    Rotation,
}

const POSITION: &str = "operandi.transform.setPosition";
const ROTATION: &str = "operandi.transform.setRotation";

pub(crate) struct FrameDialog {
    part: Part,
    form: form::Dialog,
}

/// The last numbers and mode each window ran, and the items they were for:
/// they come back only while those are still the selection (SET-12, SET-13).
#[derive(Default)]
pub(crate) struct FrameMemory(std::collections::BTreeMap<Part, (Vec<u64>, form::Values)>);

impl Operandi {
    // UIC-160/164: dialogs, menus and scripts dispatch the same parsed edit.
    pub(crate) fn run_frame_edit_line(&mut self, line: &str) {
        match operandi_core::command_line::command_for_line(&mut self.editor, line) {
            Some(Ok(Some(command))) => self.run(command),
            Some(Err(error)) => {
                self.status = error.clone();
                self.last_failure = Some(error);
            }
            _ => {}
        }
    }

    /// The bare form of a one-shot move of centers or pivots. Lines with
    /// words run through `headless_command`, with the same note.
    pub(crate) fn move_center_or_pivot(&mut self, line: &str) {
        let steps = self.editor.history.history_serial;
        self.last_failure = None;
        self.run_frame_edit_line(line);
        if self.last_failure.is_none()
            && let Some(note) = self.frame_move_note(line, steps)
        {
            self.status = note;
        }
    }

    /// What a one-shot move of centers or pivots did since `steps`. Items
    /// mode draws neither and the item stays where it is, so the status
    /// line says it (Jason, 2026-12-24). None for any other line.
    pub(crate) fn frame_move_note(&self, line: &str, steps: u64) -> Option<String> {
        let part = match line.split_whitespace().next()? {
            "operandi.center.toBounds" | "operandi.center.toPivot" => "Center",
            "operandi.pivot.toBounds" => "Pivot",
            _ => return None,
        };
        if self.editor.scene.selection.mode != Mode::Item {
            return None;
        }
        Some(if self.editor.history.history_serial == steps {
            format!("The {} is already there", part.to_lowercase())
        } else {
            format!("{part} moved; the item stays put. {part} mode shows where it is now")
        })
    }

    /// A click on Center or Pivot. Like Vertices, Edges and Polygons
    /// (`run_button_action`), a second click on the lit button turns the
    /// mode off and goes back to Items (#960).
    pub(crate) fn click_item_frame_mode(&mut self, mode: Mode, label: &str) {
        if self.editor.scene.selection.mode == mode {
            self.run(Command::Mode(Mode::Item));
        } else {
            self.execute_from(operandi_core::command_record::Source::Button, label);
        }
    }

    pub(crate) fn set_frame_command(&mut self, rotate: bool, line: &str, rest: &str) {
        let part = if rotate {
            Part::Rotation
        } else {
            Part::Position
        };
        if !rest.trim().is_empty() {
            self.run_frame_edit_line(line);
            return;
        }
        if self.has_modal() {
            return;
        }
        if self.editor.scene.active().is_none() {
            self.status = "Select an item first".into();
            self.last_failure = Some(self.status.clone());
            return;
        }
        use form::{Row, Unit};
        let (title, unit) = match part {
            Part::Position => ("Position", Unit::Distance),
            Part::Rotation => ("Rotation", Unit::Angle),
        };
        let mode = Row::segments("mode", "Mode", &["Local", "World"], 0).tip(
            match self.editor.scene.selection.mode {
                Mode::Center => {
                    "Local adds along the item's own axes. World is the value in the scene."
                }
                Mode::Pivot => {
                    "Local is measured from the item's center. World is the value in the scene."
                }
                _ => {
                    "Local is the value inside the item's parent. World is the value in the scene."
                }
            },
        );
        let rows = vec![
            mode,
            Row::number("x", "X", unit, 0.),
            Row::number("y", "Y", unit, 0.),
            Row::number("z", "Z", unit, 0.),
        ];
        let last = self.frame_memory.0.get(&part);
        let values = match last.filter(|l| l.0 == self.editor.scene.picked_items()) {
            Some((_, values)) => values.clone(),
            None => form::Values::defaults(&rows),
        };
        let form = form::Dialog::new(title, rows, values).focus("x");
        self.set_position = Some(PositionDialog::Frame(FrameDialog { part, form }));
    }

    /// Runs the window; a refused line keeps it open with the reason.
    fn frame_dialog_ok(&mut self, mut dialog: FrameDialog) {
        let (name, factor) = match dialog.part {
            Part::Position => (POSITION, 1.),
            Part::Rotation => (ROTATION, 1f64.to_radians()),
        };
        let v = &dialog.form.values;
        let mode = if v.choice("mode") == 0 {
            "local"
        } else {
            "world"
        };
        let [x, y, z] = ["x", "y", "z"].map(|axis| v.number(axis) * factor);
        let line = format!("{name} mode:{mode} x:{x} y:{y} z:{z}");
        match self.execute_dialog_line(&line) {
            Ok(()) => {
                let items = self.editor.scene.picked_items();
                let last = (items, dialog.form.values);
                self.frame_memory.0.insert(dialog.part, last);
            }
            Err(error) => {
                dialog.form.error = Some(error);
                self.set_position = Some(PositionDialog::Frame(dialog));
            }
        }
    }

    pub(crate) fn show_frame_dialog(&mut self, ctx: &Context, mut dialog: FrameDialog) {
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => {}
            form::Outcome::Ok => self.frame_dialog_ok(dialog),
            _ => self.set_position = Some(PositionDialog::Frame(dialog)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_on_center_or_pivot_goes_back_to_items() {
        for (mode, label) in [(Mode::Center, "Center"), (Mode::Pivot, "Pivot")] {
            let mut a = Operandi::empty();
            a.click_item_frame_mode(mode, label);
            assert_eq!(a.editor.scene.selection.mode, mode, "{}", a.status);
            a.click_item_frame_mode(mode, label);
            assert_eq!(a.editor.scene.selection.mode, Mode::Item, "{label}");
        }
    }

    /// SET-10, SET-12, SET-13: 0 and Local at first, the last numbers for
    /// the same item, and 0 and Local again for another one.
    #[test]
    fn the_window_keeps_its_numbers_for_the_same_item_only() {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        let first = a.editor.scene.selection.item.unwrap();
        a.run(Command::NewMesh);
        a.run(Command::SelectItem(Some(first)));
        let open = |a: &mut Operandi| -> FrameDialog {
            a.execute(POSITION);
            match a.set_position.take() {
                Some(PositionDialog::Frame(dialog)) => dialog,
                _ => panic!("{}", a.status),
            }
        };
        let mut dialog = open(&mut a);
        let shown = |d: &FrameDialog| (d.form.values.choice("mode"), d.form.values.number("x"));
        assert_eq!(shown(&dialog), (0, 0.));
        dialog.form.values.set("x", form::Value::Number(2.));
        a.frame_dialog_ok(dialog);
        assert!(a.set_position.is_none(), "{}", a.status);
        assert_eq!(
            a.editor.scene.item(first).unwrap().transform.translation.x,
            2.
        );
        assert_eq!(shown(&open(&mut a)), (0, 2.));
        a.run(Command::SelectItem(Some(first + 1)));
        assert_eq!(shown(&open(&mut a)), (0, 0.));
    }

    #[test]
    fn center_and_pivot_switch_straight_to_each_other() {
        let mut a = Operandi::empty();
        a.click_item_frame_mode(Mode::Center, "Center");
        a.click_item_frame_mode(Mode::Pivot, "Pivot");
        assert_eq!(a.editor.scene.selection.mode, Mode::Pivot, "{}", a.status);
    }
}
