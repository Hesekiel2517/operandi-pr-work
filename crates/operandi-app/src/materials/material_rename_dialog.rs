//! **Rename Material…** (#299): a Material Group's right-click menu in the
//! Shader Tree asks for a new name and runs `operandi.material.rename`
//! (`Command::RenameMaterial`), one undo step. The menu is a provisional
//! place (SPECIFICATION_QUESTIONS, "Where Rename Material lives"). The
//! menu's plain **Rename…** still changes only the group's label.
use crate::*;
use operandi_core::shader_tree::{NodeId, NodeKind, TagMask, TagType};

pub(crate) struct RenameMaterialDialog {
    /// The material being renamed.
    old: String,
    form: form::Dialog,
}

/// The menu item's name, also the dialog's title (UIC-81).
const TITLE: &str = "Rename Material…";

/// Why `new` can't be the new name, checked as the user types (the
/// command checks again).
fn refusal(names: &[String], old: &str, new: &str) -> Option<String> {
    let new = new.trim();
    if new.is_empty() {
        Some("Type a material name".into())
    } else if operandi_core::material::is_default_name(new) {
        Some(format!("{new} is the default material's name"))
    } else if new != old && names.iter().any(|m| m == new) {
        Some(format!("A material named {new} already exists"))
    } else {
        None
    }
}

impl Operandi {
    /// The material tag Material Group `id` masks, when it names one that
    /// can be renamed (not the default material).
    fn group_material(&self, id: NodeId) -> Option<String> {
        let node = self.editor.scene.shader_tree.get(id)?;
        let NodeKind::Group(g) = &node.kind else {
            return None;
        };
        let TagMask::Name(tag) = &g.tag else {
            return None;
        };
        (g.tag_type == TagType::Material
            && !operandi_core::material::is_default_name(tag)
            && self.editor.scene.material_names().contains(tag))
        .then(|| tag.clone())
    }

    /// The menu item, on a Material Group's right-click menu only.
    pub(crate) fn rename_material_menu_item(&mut self, ui: &mut Ui, id: NodeId) {
        let Some(old) = self.group_material(id) else {
            return;
        };
        if ui
            .button(TITLE)
            .on_hover_text(format!(
                "Rename the material {old} everywhere: its polygons, masks and Material layer"
            ))
            .clicked()
        {
            ui.close();
            self.open_rename_material(old);
        }
    }

    /// Opens the dialog for material `old`, its name as the starting text.
    pub(crate) fn open_rename_material(&mut self, old: String) {
        if self.has_modal() {
            self.status = "Close the open dialog before Rename Material".into();
            return;
        }
        let rows = vec![
            form::Row::text("name", "Name", &old)
                .fresh()
                .tip("The material's new name, on its polygons, masks and Material layer"),
        ];
        let form = self.form_dialog(TITLE, rows).focus("name");
        self.shading.rename_material = Some(RenameMaterialDialog { old, form });
    }

    /// One frame of the open dialog: OK renames, Cancel changes nothing.
    pub(crate) fn rename_material_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.shading.rename_material.take() else {
            return;
        };
        let names = self.editor.scene.material_names();
        let typed = dialog.form.values.text("name").to_owned();
        dialog.form.block_ok(refusal(&names, &dialog.old, &typed));
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => self.status = "Rename Material canceled".into(),
            form::Outcome::Ok => {
                let new = typed.trim().to_owned();
                if self.run_ok(Command::RenameMaterial {
                    old: dialog.old.clone(),
                    new: new.clone(),
                }) {
                    self.status = format!("Rename Material: {} is now {new}", dialog.old);
                } else {
                    dialog.form.error = Some(self.status.clone());
                    self.shading.rename_material = Some(dialog);
                }
            }
            _ => self.shading.rename_material = Some(dialog),
        }
    }
}
