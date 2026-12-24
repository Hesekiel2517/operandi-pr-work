//! The Schematic's Python Expression (operandi-core rig_python.rs): its
//! entry in Add ▾, Edit Script… in its node menu, and the script window,
//! where Apply Script writes and approves the script for this computer in
//! one undo step (`operandi.rig.pythonSet`, with the approval token only
//! Properties and the bridge make), and the last run's value, error or
//! printed text shows under it.
use crate::*;
use operandi_core::rig_python;
use serde_json::json;

/// Width of the script window's editor, in points.
const SCRIPT_WIDTH: f32 = 520.;
/// Rows the editor shows.
const SCRIPT_ROWS: usize = 16;

/// The script being edited: which piece, and the text so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ScriptEdit {
    pub(crate) piece: u64,
    pub(crate) text: String,
}

/// The `pythonSet` arguments that write `text` to `piece`, approved here.
pub(crate) fn apply_args(piece: u64, text: &str) -> serde_json::Map<String, serde_json::Value> {
    let a = json!({
        "piece": piece,
        "code": text,
        "trust": operandi_core::meshop_python::trust_token(text),
    });
    a.as_object().cloned().unwrap_or_default()
}

impl Operandi {
    /// The Add ▾ menu's Script section: a new Python Expression on `item`.
    pub(super) fn schematic_add_python(&mut self, ui: &mut Ui, item: u64, lines: &mut Vec<String>) {
        ui.label(egui::RichText::new("Script").weak());
        let line = format!("operandi.rig.pythonAdd item:{item}");
        if ui
            .button(rig_python::LABEL)
            .on_hover_text(format!("{}\n{line}", rig_python::ABOUT))
            .clicked()
        {
            lines.push(line);
            self.schematic.place_new_piece = true;
            ui.close();
        }
    }

    /// A Python Expression node's menu starts with Edit Script…; returns
    /// whether it was picked.
    pub(super) fn schematic_script_menu(&mut self, ui: &mut Ui, id: &str) -> bool {
        let Some(piece) = id.parse::<u64>().ok().filter(|&id| {
            self.editor
                .scene
                .animation
                .rig
                .piece(id)
                .is_some_and(|p| p.kind == rig_python::KIND)
        }) else {
            return false;
        };
        let picked = ui
            .button("Edit Script…")
            .on_hover_text(
                "Write the Python script: run(inputs) returns the output; '# inputs: a, b' adds input ports\noperandi.rig.pythonSet",
            )
            .clicked();
        if picked {
            self.open_script_edit(piece);
        }
        ui.separator();
        picked
    }

    /// Opens the script window for Python Expression `piece`.
    pub(crate) fn open_script_edit(&mut self, piece: u64) {
        let text = self
            .editor
            .scene
            .animation
            .rig
            .piece(piece)
            .map(|p| rig_python::code(p).to_owned())
            .unwrap_or_default();
        self.schematic.script_edit = Some(ScriptEdit { piece, text });
    }

    /// The script window (UIC-03): Apply Script writes and approves it
    /// (one undo step) and keeps the window open to see the result; Close
    /// leaves without writing what wasn't applied.
    pub(super) fn schematic_script_prompt(&mut self, ui: &Ui) {
        let Some(mut edit) = self.schematic.script_edit.clone() else {
            return;
        };
        let Some(piece) = self.editor.scene.animation.rig.piece(edit.piece).cloned() else {
            self.schematic.script_edit = None;
            return;
        };
        let mut close = false;
        let mut apply = false;
        egui::Area::new(egui::Id::new("schematic-python-script"))
            .anchor(egui::Align2::CENTER_TOP, vec2(0., 40.))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.label(format!("{} {}", rig_python::LABEL, piece.id));
                    let field = ui.add(
                        crate::controls::field_edit::multiline(&mut edit.text)
                            .code_editor()
                            .desired_rows(SCRIPT_ROWS)
                            .desired_width(SCRIPT_WIDTH)
                            .hint_text(rig_python::DEFAULT_CODE),
                    );
                    // UIC-51: Tab moves on, as in every text field.
                    crate::numeric_tab::register(ui, &field, None);
                    if !rig_python::approved(&piece) {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            "Not approved on this computer: read it, then Apply Script",
                        );
                    }
                    match rig_python::outcome(piece.id) {
                        Some(o) if o.error.is_some() => {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                o.error.unwrap_or_default(),
                            );
                        }
                        Some(o) => {
                            ui.label(match o.value {
                                Some(v) => format!("Out = {v:.6}"),
                                None => "Out: left as it is (run returned None)".into(),
                            });
                        }
                        None => {}
                    }
                    if let Some(o) = rig_python::outcome(piece.id).filter(|o| !o.printed.is_empty())
                    {
                        ui.label(egui::RichText::new(o.printed).monospace().weak());
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button("Apply Script")
                            .on_hover_text(
                                "Write the script, approve it for this computer and run it (one undo step)\noperandi.rig.pythonSet",
                            )
                            .clicked()
                        {
                            apply = true;
                        }
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    });
                });
            });
        if apply {
            let args = apply_args(edit.piece, &edit.text);
            if let Err(e) =
                operandi_core::command_exec::run(&mut self.editor, "operandi.rig.pythonSet", &args)
            {
                self.status = e;
            }
        }
        self.schematic.script_edit = (!close).then_some(edit);
    }
}
