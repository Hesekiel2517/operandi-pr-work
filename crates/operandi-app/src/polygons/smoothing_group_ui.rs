//! Smoothing groups in the app (missing-tools-2026-12-30, SMG-10..34): the
//! Set Smoothing Group and Select by Smoothing Group dialogs, and the
//! Smoothing Group Manager, a palette of its own (UIC-183/205).
//!
//! Every button and dialog runs its registry command (UIC-164), so a typed
//! line, the MCP bridge and the palette do the same thing.
use crate::command_handlers::{Commands, on, on_words};
use crate::*;
use operandi_core::command_record::quote_text;
use operandi_core::smoothing_groups::{LETTERS, LetterState, LetterStates, typed};

/// The palette's hash (palettes/smoothing-groups.json).
pub(crate) const PALETTE: &str = "smoothingGroups";

/// Letter buttons in a row (SMG-20).
const PER_ROW: usize = 6;
/// The three sections: their names and how many of `LETTERS` each takes.
const SECTIONS: [(&str, usize); 3] = [("a-z", 26), ("A-Z", 26), ("0-9", 10)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// SMG-10: the text becomes the label.
    Set,
    /// SMG-30..33.
    Select,
}
impl Ask {
    fn title(self) -> &'static str {
        match self {
            Self::Set => "Set Smoothing Group",
            Self::Select => "Select by Smoothing Group",
        }
    }
    fn rows(self) -> Vec<form::Row> {
        use form::Row;
        match self {
            Self::Set => vec![Row::text("name", "Smoothing Group", "").fresh().tip(
                "Letters and digits; each one is a group of its own. Leave it empty to remove \
                 the group",
            )],
            Self::Select => vec![
                Row::text("smgp", "Smoothing Group", "").fresh().tip(
                    "Polygons with any of these letters; empty finds the polygons without a group",
                ),
                Row::check("exact", "Exact Match Only", false)
                    .tip("Only polygons with exactly these letters"),
                Row::choice(
                    "mode",
                    "Mode",
                    &["Set", "Add to Selection", "Remove from Selection"],
                    0,
                ),
            ],
        }
    }
    /// The command line the dialog's values make.
    fn line(self, v: &form::Values) -> String {
        match self {
            Self::Set => format!("poly.setSmooth name:{}", quote_text(&typed(v.text("name")))),
            Self::Select => format!(
                "select.smgp mode:{} smgp:{} exact:{}",
                ["set", "add", "remove"][v.choice("mode").min(2)],
                quote_text(v.text("smgp")),
                v.bool("exact")
            ),
        }
    }
}

/// What the letter buttons' lights were worked out from: reading every
/// polygon's label each frame would be slow on a big mesh.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    revision: u64,
    steps: u64,
    item: Option<u64>,
    mode: Mode,
    mesh: usize,
}

#[derive(Default)]
pub(crate) struct SmoothingGroupUi {
    pub(crate) dialog: Option<(Ask, form::Dialog)>,
    lights: Option<(Seen, LetterStates)>,
}

/// The line a click on `letter` runs (SMG-21, SMG-22).
fn click_line(letter: char, keys: egui::Modifiers) -> String {
    let select = |mode| format!("select.smgp mode:{mode} smgp:{letter}");
    if keys.alt {
        select("set")
    } else if keys.shift {
        select("add")
    } else if keys.ctrl || keys.command {
        select("remove")
    } else {
        format!("poly.smgp smgp:{letter} mode:toggle")
    }
}

impl Operandi {
    pub(crate) fn open_smoothing_group(&mut self, ask: Ask) {
        if self.smoothing_group.dialog.is_some() {
            return;
        }
        if self.has_modal() {
            self.status = format!("Close the open dialog before {}", ask.title());
            return;
        }
        let key = match ask {
            Ask::Set => "name",
            Ask::Select => "smgp",
        };
        let form = self.form_dialog(ask.title(), ask.rows()).focus(key);
        self.smoothing_group.dialog = Some((ask, form));
    }

    /// The open dialog, once per frame.
    pub(crate) fn smoothing_group_dialog(&mut self, ctx: &Context) {
        let Some((ask, mut form)) = self.smoothing_group.dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut form) {
            form::Outcome::Cancel => {
                self.status = format!("{} canceled; nothing changed", ask.title());
            }
            form::Outcome::Ok => {
                self.remember_form(&form);
                if let Err(e) = self.smoothing_line(&ask.line(&form.values)) {
                    form.error = Some(e);
                    self.smoothing_group.dialog = Some((ask, form));
                }
            }
            _ => self.smoothing_group.dialog = Some((ask, form)),
        }
    }

    /// Runs one of the lines above; a refusal comes back as its reason.
    fn smoothing_line(&mut self, line: &str) -> Result<()> {
        self.execute_reporting(self.history.ui_source, line)
    }

    /// Which letters the target polygons have, kept until something changes.
    pub(crate) fn smoothing_lights(&mut self) -> LetterStates {
        let e = &self.editor;
        let seen = Seen {
            revision: e.revision,
            steps: e.history.history_serial,
            item: e.scene.selection.item,
            mode: e.scene.selection.mode,
            mesh: e.scene.active().map_or(0, |i| {
                std::ptr::from_ref::<operandi_core::Mesh>(&i.mesh) as usize
            }),
        };
        if let Some((was, lights)) = &self.smoothing_group.lights
            && *was == seen
        {
            return *lights;
        }
        let lights = e.scene.smoothing_letters();
        self.smoothing_group.lights = Some((seen, lights));
        lights
    }

    /// The manager's body (PanelKind::SmoothingGroups, SMG-20).
    pub(crate) fn smoothing_group_panel(&mut self, ui: &mut Ui) {
        let lights = self.smoothing_lights();
        let mut line = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut letters = LETTERS.chars();
            for (name, count) in SECTIONS {
                let letters: Vec<char> = letters.by_ref().take(count).collect();
                crate::form::rows::section(ui, name, true, |ui| {
                    letter_grid(ui, &letters, lights, &mut line);
                });
            }
            ui.separator();
            for (label, command, tip) in [
                (
                    "Set Explicit...",
                    "Set Smoothing Group",
                    "Type the whole smoothing group; an empty one removes it",
                ),
                (
                    "Select Explicit...",
                    "Select by Smoothing Group",
                    "Type the smoothing group to select",
                ),
                (
                    "Expand Selection by Smoothing Group",
                    "Expand Selection by Smoothing Group",
                    "Grow the selection over neighbors that share a smoothing group",
                ),
            ] {
                let size = vec2(ui.available_width(), 0.);
                if ui
                    .add(egui::Button::new(label).min_size(size))
                    .on_hover_text(tip)
                    .clicked()
                {
                    line = Some(command.to_owned());
                }
            }
        });
        if let Some(line) = line {
            self.execute(&line);
        }
    }
}

/// One section's letters, six in a row, each lit by `lights`.
fn letter_grid(ui: &mut Ui, letters: &[char], lights: LetterStates, line: &mut Option<String>) {
    let gap = ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - gap * (PER_ROW - 1) as f32) / PER_ROW as f32).max(16.);
    for row in letters.chunks(PER_ROW) {
        ui.horizontal(|ui| {
            for &letter in row {
                let state = lights.of(letter);
                let mut button = egui::Button::new(letter.to_string())
                    .min_size(vec2(width, 0.))
                    .selected(state == LetterState::On);
                if state == LetterState::Mixed {
                    button = button.stroke(egui::Stroke::new(1_f32, theme::chrome::active()));
                }
                let held = match state {
                    LetterState::On => "All of these polygons have it: click to take it off",
                    LetterState::Mixed => "Some of these polygons have it: click to add the rest",
                    LetterState::Off => "Click to add these polygons",
                };
                let tip = format!(
                    "Smoothing group {letter}\n{held}\n{} selects its polygons, Shift adds them, \
                     Ctrl takes them out",
                    if cfg!(target_os = "macos") {
                        "Option"
                    } else {
                        "Alt"
                    },
                );
                if ui.add(button).on_hover_text(tip).clicked() {
                    *line = Some(click_line(letter, ui.input(|i| i.modifiers)));
                }
            }
        });
    }
}

pub(crate) fn register(r: &mut Commands) {
    on(r, &["smoothing group manager..."], |a, _| {
        a.toggle_palette(PALETTE)
    });
    on(r, &["set smoothing group"], |a, _| {
        a.open_smoothing_group(Ask::Set)
    });
    on(r, &["select by smoothing group"], |a, _| {
        a.open_smoothing_group(Ask::Select)
    });
    on(r, &["expand selection by smoothing group"], |a, _| {
        a.execute("select.smgp mode:expand")
    });
    // Bare, the script commands open their dialogs, as poly.setPart does.
    on_words(r, &["poly.setSmooth"], |a, c| {
        if c.rest.trim().is_empty() {
            a.open_smoothing_group(Ask::Set);
        } else {
            a.headless_command(c.line);
        }
    });
    on_words(r, &["select.smgp"], |a, c| {
        if c.rest.trim().is_empty() {
            a.open_smoothing_group(Ask::Select);
        } else {
            a.headless_command(c.line);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Operandi {
        let mut a = crate::tests::box_app();
        a.run(Command::Mode(Mode::Polygon));
        a
    }
    fn pick(a: &mut Operandi, faces: &[u32]) {
        let item = a.editor.scene.selection.item.unwrap();
        for (i, &f) in faces.iter().enumerate() {
            a.run(Command::Select {
                item,
                hit: operandi_core::Component::Polygon(f),
                replace: i == 0,
                remove: false,
            });
        }
    }
    fn label(a: &Operandi, face: usize) -> Option<String> {
        let mesh = &a.editor.scene.active().unwrap().mesh;
        mesh.attributes
            .smoothing_labels
            .get(face)
            .cloned()
            .flatten()
    }

    /// SMG-20: the manager opens as a palette, in a..z, A..Z, 0..9 order.
    #[test]
    fn the_manager_opens() {
        let mut a = cube();
        a.execute("Smoothing Group Manager...");
        assert!(a.palette_open(PALETTE), "{}", a.status);
        assert_eq!(SECTIONS.iter().map(|s| s.1).sum::<usize>(), LETTERS.len());
    }

    /// SMG-21/22: what a click does, and the lights follow every change.
    #[test]
    fn a_letter_turns_on_and_off_and_its_light_follows() {
        let mut a = cube();
        pick(&mut a, &[0, 1]);
        assert_eq!(a.smoothing_lights().of('A'), LetterState::Off);
        let click = |a: &mut Operandi, keys| {
            a.execute(&click_line('A', keys));
        };
        click(&mut a, egui::Modifiers::NONE);
        assert_eq!(label(&a, 1).as_deref(), Some("A"), "{}", a.status);
        assert_eq!(a.smoothing_lights().of('A'), LetterState::On);
        pick(&mut a, &[1, 2]);
        assert_eq!(a.smoothing_lights().of('A'), LetterState::Mixed);
        click(&mut a, egui::Modifiers::NONE);
        assert_eq!(label(&a, 2).as_deref(), Some("A"));
        a.run(Command::Undo);
        assert_eq!(label(&a, 2), None);
        assert_eq!(a.smoothing_lights().of('A'), LetterState::Mixed);
        // Alt selects, Ctrl takes out, Shift adds.
        click(&mut a, egui::Modifiers::ALT);
        assert_eq!(a.editor.scene.selection.faces.to_vec(), [0, 1]);
        click(&mut a, egui::Modifiers::CTRL);
        assert!(a.editor.scene.selection.faces.is_empty());
        click(&mut a, egui::Modifiers::SHIFT);
        assert_eq!(a.editor.scene.selection.faces.to_vec(), [0, 1]);
        click(&mut a, egui::Modifiers::NONE);
        assert_eq!(label(&a, 0), None, "all had it, so it goes");
    }

    /// SMG-10: bare opens the dialog; its text replaces, empty removes.
    #[test]
    fn the_set_dialog_replaces_and_removes() {
        let mut a = cube();
        a.execute("poly.setSmooth");
        let (ask, form) = a.smoothing_group.dialog.as_mut().expect("open");
        form.values.set("name", form::Value::Text("B A".into()));
        let line = ask.line(&form.values);
        a.smoothing_group.dialog = None;
        a.smoothing_line(&line).unwrap();
        assert_eq!(label(&a, 5).as_deref(), Some("AB"));
        let empty = Ask::Set.line(&a.form_dialog("x", Ask::Set.rows()).values);
        a.smoothing_line(&empty).unwrap();
        assert_eq!(label(&a, 5), None);
    }

    /// SMG-12: an edge selection says why nothing changes.
    #[test]
    fn a_selected_edge_says_why() {
        let mut a = cube();
        a.run(Command::Mode(Mode::Edge));
        let edge = a.editor.scene.active().unwrap().mesh.edges()[0];
        a.editor.scene.selection.edges = vec![edge].into();
        let why = a.smoothing_line("poly.setSmooth A").unwrap_err();
        assert_eq!(why, operandi_core::smoothing_groups::NEEDS_POLYGONS);
    }
}
