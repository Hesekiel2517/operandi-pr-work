//! A pie slot that runs a stored macro: Holds > Macro (#2778). The slot
//! stores the plain line `@{<name>}`, so it works like any other slot
//! (UIC-309).
use super::*;
use crate::macro_store;

/// The stored macro `line` runs, when that is all it does. A macro file
/// given by its path, or a macro with arguments, stays a command.
pub(super) fn line_macro(line: &str) -> Option<String> {
    let (name, args) = operandi_core::macro_file::split_run_line(line)?.ok()?;
    let stored = args.is_empty() && !name.is_empty() && !macro_store::is_path(&name);
    stored.then_some(name)
}

impl Operandi {
    /// A Macro slot's row: the stored macros to choose from, and in red the
    /// one it runs when that is gone.
    pub(super) fn pie_macro_pick(
        &mut self,
        ui: &mut Ui,
        id: &str,
        i: usize,
        control: Option<&Control>,
    ) {
        let folder = self.environment.paths().macros();
        let current = control
            .and_then(|c| c.command.as_deref())
            .and_then(line_macro);
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Macro"));
            let menu = crate::controls::dropdown::ComboBox::from_id_salt(("pie-slot-macro", id, i))
                .selected_text(current.as_deref().unwrap_or("Choose a macro…"))
                .show_ui(ui, |ui| {
                    let stored = macro_store::list(&folder);
                    if stored.is_empty() {
                        ui.weak("No macros stored yet");
                    }
                    for stored in stored {
                        let lit = current.as_ref() == Some(&stored.name);
                        if ui.selectable_label(lit, &stored.name).clicked() {
                            picked = Some(stored.name);
                        }
                    }
                });
            self.form_editor
                .rects
                .insert("Choose Macro".into(), menu.response.rect);
        });
        if let Some(name) = &current
            && macro_store::find(&folder, name).is_none()
        {
            ui.horizontal(|ui| {
                ui.add_space(100.);
                ui.colored_label(theme::error(), format!("No macro is called {name}"));
            });
        }
        if let Some(name) = picked.filter(|name| current.as_ref() != Some(name)) {
            self.pie_macro_chosen(id, i, &name);
        }
    }

    /// Slot `i` of pie `id` runs the stored macro `name`. A label the user
    /// typed stays; an empty one, or the old macro's name, becomes its name.
    pub(crate) fn pie_macro_chosen(&mut self, id: &str, i: usize, name: &str) {
        let control = self.forms.get(id).and_then(|f| f.controls.get(i));
        let old = control.map(|c| c.label.clone()).unwrap_or_default();
        let old_name = control
            .and_then(|c| c.command.as_deref())
            .and_then(line_macro);
        let keep = !old.is_empty() && old_name.as_ref() != Some(&old);
        let label = if keep { old } else { name.to_owned() };
        self.form_editor.pie_kind = None;
        self.execute(&format!(
            "operandi.form.slot index:{i} line:{} label:{} form:{id}",
            word(&format!("@{{{name}}}")),
            word(&label)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_line_that_just_runs_a_stored_macro_is_one() {
        assert_eq!(line_macro("@{My Macro}").as_deref(), Some("My Macro"));
        assert_eq!(line_macro("@Road").as_deref(), Some("Road"));
        for line in ["@{My Macro} 3", "@{/a b/c.lxm}", "@", "poly.flip", ""] {
            assert_eq!(line_macro(line), None, "{line}");
        }
    }
}
