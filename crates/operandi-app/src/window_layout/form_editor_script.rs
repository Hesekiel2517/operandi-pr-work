//! A pie slot that runs a Python script: Holds > Script (Jason,
//! 2026-12-30). The slot stores a plain command line, `operandi.python.run
//! file:{<path>}`, so it works like any other slot (UIC-309); this is the
//! file window that writes it.
//!
//! `operandi.form.chooseScript index:<n> form:<id>`.
use super::*;
use std::path::Path;

/// The command that asks for a pie slot's script.
pub(crate) const COMMAND: &str = "operandi.form.chooseScript";

/// The script file `line` runs, when that is all it does.
pub(super) fn line_script(line: &str) -> Option<String> {
    let words = operandi_core::command_line::tokens(line).ok()?;
    let [name, file] = words.as_slice() else {
        return None;
    };
    if !name.eq_ignore_ascii_case("operandi.python.run") {
        return None;
    }
    let (key, path) = file.split_once(':')?;
    (key.eq_ignore_ascii_case("file") && !path.is_empty()).then(|| path.to_owned())
}

/// A script's name on its slot: the file's, without `.py`.
fn script_name(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Operandi {
    /// `operandi.form.chooseScript`: asks for the script pie `form:`'s slot
    /// `index:` runs.
    pub(crate) fn form_run_choose_script(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["index", "form"])?;
        let index = index_arg(a[0].as_deref(), "index")?;
        let id = a[1]
            .clone()
            .or_else(|| self.form_editor.selected.as_ref().map(|(f, _)| f.clone()))
            .ok_or("Give form: (or select a pie in the Form Editor)")?;
        let form = self
            .forms
            .get(&id)
            .ok_or_else(|| format!("No form called {id}"))?;
        if form.style != Style::Pie {
            return Err(format!("{id} isn't a pie"));
        }
        if index >= crate::pie_menu::SLOTS {
            return Err(format!("{id} has no slot {index}"));
        }
        let folder = self.scripts_folder();
        let _ = std::fs::create_dir_all(&folder);
        self.status = "Choose a Python script for the slot".into();
        if !self.choose(
            crate::file_chooser::Choose::Script {
                folder,
                title: "Choose Script",
            },
            crate::file_chooser::Purpose::PieScript(id, index),
        ) {
            return Err(
                "No file panel is available; type operandi.python.run file:{<path>} as the slot's Command"
                    .into(),
            );
        }
        // A panel that answered at once has already set the slot.
        Ok(self.status.clone())
    }

    /// The file window answered: slot `index` of pie `form` runs `path`.
    /// A label the user typed stays; an empty one, or the old script's
    /// name, becomes this script's name.
    pub(crate) fn pie_script_chosen(&mut self, form: &str, index: usize, path: &Path) {
        let path = path.display().to_string();
        let control = self.forms.get(form).and_then(|f| f.controls.get(index));
        let old_label = control.map(|c| c.label.clone()).unwrap_or_default();
        let old_name = control
            .and_then(|c| c.command.as_deref())
            .and_then(line_script)
            .map(|old| script_name(&old));
        let keep = !old_label.is_empty() && old_name.as_ref() != Some(&old_label);
        let label = if keep { old_label } else { script_name(&path) };
        self.form_editor.pie_kind = None;
        self.execute(&format!(
            "operandi.form.slot index:{index} line:{} label:{} form:{form}",
            word(&format!("operandi.python.run file:{}", word(&path))),
            word(&label)
        ));
    }

    /// A Script slot's row: Choose File… and the script it runs, in red
    /// when the file is gone.
    pub(super) fn pie_script_pick(
        &mut self,
        ui: &mut Ui,
        id: &str,
        i: usize,
        control: Option<&Control>,
    ) {
        let current = control
            .and_then(|c| c.command.as_deref())
            .and_then(line_script);
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new("Script"));
            let choose = ui
                .button("Choose File…")
                .on_hover_text("Choose the Python script (.py) this slot runs");
            self.form_editor
                .rects
                .insert("Choose Script".into(), choose.rect);
            if choose.clicked() {
                self.execute(&format!("{COMMAND} index:{i} form:{id}"));
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(100.);
            match &current {
                Some(path) if !Path::new(path).exists() => {
                    ui.colored_label(theme::error(), format!("Missing file: {path}"));
                }
                Some(path) => {
                    ui.weak(path);
                }
                None => {
                    ui.weak("No script chosen");
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_line_that_just_runs_a_file_is_a_script() {
        assert_eq!(
            line_script("operandi.python.run file:{/my scripts/a{1}.py}").as_deref(),
            Some("/my scripts/a{1}.py")
        );
        assert_eq!(
            line_script("Operandi.Python.Run file:/a.py").as_deref(),
            Some("/a.py")
        );
        for line in [
            "operandi.python.run code:{print(1)}",
            "operandi.python.run",
            "operandi.python.run file:",
            "operandi.python.console open:true",
            "Toggle Grid",
        ] {
            assert_eq!(line_script(line), None, "{line}");
        }
    }
}
