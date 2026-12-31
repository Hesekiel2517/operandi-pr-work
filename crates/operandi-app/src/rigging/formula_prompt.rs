//! The Edit Expression prompt (#1194): the formula of an Expression node,
//! or the four of an Expression Multi, typed over the Schematic. It opens
//! from the node's right-click menu and when Add ▾ makes a new one. OK
//! sets every formula in one undo step.
use eframe::egui::{self, Ui, vec2};
use operandi_core::rig::{self, Piece};
use operandi_core::rig_expression::Expr;
use operandi_core::rigging::formula_node;

use crate::Operandi;

/// How wide a formula field is, in points: room for a typical formula
/// without the prompt filling the page.
const FIELD_WIDTH: f32 = 320.;

/// How far below the page's top edge the prompt opens, in points.
const TOP_GAP: f32 = 40.;

/// One formula being typed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Formula {
    /// The command argument that sets it (`expr`, `exprX`...).
    pub(crate) name: &'static str,
    /// The output it feeds.
    pub(crate) output: &'static str,
    pub(crate) text: String,
}

/// The open prompt: which piece, its formulas, and why the last OK was
/// refused (the formula's index and the reason).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FormulaEdit {
    pub(crate) piece: u64,
    pub(crate) formulas: Vec<Formula>,
    pub(crate) error: Option<(usize, String)>,
    /// The field to put the keyboard in on the next frame.
    focus: Option<usize>,
}

/// Whether `p` is a node with formulas to type.
pub(crate) fn takes_formulas(p: &Piece) -> bool {
    !formula_node::formula_names(&p.kind).is_empty()
}

/// The line that sets `piece`'s formulas, or which one can't be read and
/// why. An Expression Multi's can be empty as long as one isn't.
pub(crate) fn formulas_line(piece: u64, formulas: &[Formula]) -> Result<String, (usize, String)> {
    if formulas.iter().all(|f| f.text.trim().is_empty()) {
        return Err((0, "Type a formula, like a * 2".into()));
    }
    let mut line = format!("operandi.rig.modifierSet piece:{piece}");
    for (i, formula) in formulas.iter().enumerate() {
        let text = formula.text.trim();
        // The command line quotes the formula in braces.
        if text.contains(['{', '}']) {
            return Err((i, "A formula can't contain { or }".into()));
        }
        if !text.is_empty() {
            Expr::parse(text)
                .map_err(|e| (i, format!("Error at {}: {}", e.position + 1, e.message)))?;
        }
        line.push_str(&format!(" {}:{{{text}}}", formula.name));
    }
    Ok(line)
}

impl Operandi {
    /// #1194: a formula node's menu starts with Edit Expression…, which
    /// opens the prompt. Returns whether it was picked.
    pub(super) fn schematic_expression_menu(&mut self, ui: &mut Ui, id: &str) -> bool {
        let rig = &self.editor.scene.animation.rig;
        let piece = id.parse().ok().and_then(|id| rig.piece(id));
        let Some(piece) = piece.filter(|p| takes_formulas(p)).map(|p| p.id) else {
            return false;
        };
        let picked = ui
            .button("Edit Expression…")
            .on_hover_text(
                "Type the formula; each name in it (other than time and frame) becomes an input port\noperandi.rig.modifierSet expr:",
            )
            .clicked();
        if picked {
            self.open_expression_edit(piece);
        }
        ui.separator();
        picked
    }

    /// Opens the prompt for `piece`, with its formulas so far.
    pub(crate) fn open_expression_edit(&mut self, piece: u64) {
        let Some(p) = self.editor.scene.animation.rig.piece(piece) else {
            return;
        };
        let formulas = formula_node::formula_names(&p.kind)
            .iter()
            .zip(rig::modifier_outputs(&p.kind))
            .map(|(name, output)| Formula {
                name,
                output,
                text: p.names.get(*name).cloned().unwrap_or_default(),
            })
            .collect();
        self.schematic.expression_edit = Some(FormulaEdit {
            piece,
            formulas,
            error: None,
            focus: Some(0),
        });
    }

    /// The prompt (UIC-03): OK (or Enter) sets the formulas in one undo
    /// step; one that doesn't parse keeps the prompt open with the reason
    /// under it. Esc or Cancel closes it.
    pub(super) fn schematic_expression_prompt(&mut self, ui: &Ui, lines: &mut Vec<String>) {
        let Some(mut edit) = self.schematic.expression_edit.clone() else {
            return;
        };
        let mut close = false;
        egui::Area::new(egui::Id::new("schematic-expression"))
            .anchor(egui::Align2::CENTER_TOP, vec2(0., TOP_GAP))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.label("Edit Expression");
                    let enter = formula_fields(ui, &mut edit);
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() || enter {
                            match formulas_line(edit.piece, &edit.formulas) {
                                Ok(line) => {
                                    lines.push(line);
                                    close = true;
                                }
                                Err((i, why)) => {
                                    edit.focus = Some(i);
                                    edit.error = Some((i, why));
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            });
        close |= ui.input(|i| i.key_pressed(egui::Key::Escape));
        self.schematic.expression_edit = (!close).then_some(edit);
    }
}

/// A field per formula, named by its output when there are several, with
/// the error under the one it's about. Returns whether Enter was pressed
/// in one.
fn formula_fields(ui: &mut Ui, edit: &mut FormulaEdit) -> bool {
    let several = edit.formulas.len() > 1;
    let focus = edit.focus.take();
    let mut enter = false;
    egui::Grid::new("schematic-formulas").show(ui, |ui| {
        for (i, formula) in edit.formulas.iter_mut().enumerate() {
            if several {
                ui.label(formula.output);
            }
            let hint = if i == 0 { "a * 2 + sin(time)" } else { "" };
            // Sized here: a grid cell offers a field only its own small width.
            let field = ui.add_sized(
                vec2(FIELD_WIDTH, ui.spacing().interact_size.y),
                crate::controls::field_edit::singleline(&mut formula.text)
                    .font(egui::TextStyle::Monospace)
                    .hint_text(hint),
            );
            crate::numeric_tab::register(ui, &field, Some(&formula.text));
            if focus == Some(i) {
                field.request_focus();
            }
            enter |= field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
            if let Some((_, why)) = edit.error.as_ref().filter(|(at, _)| *at == i) {
                if several {
                    ui.label("");
                }
                ui.colored_label(ui.visuals().error_fg_color, why);
                ui.end_row();
            }
        }
    });
    enter
}
