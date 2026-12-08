//! **Rename Material…** (#299): a Material Group's right-click menu in the
//! Shader Tree asks for a new name and runs `operandi.material.rename`
//! (`Command::RenameMaterial`), one undo step. The menu is a provisional
//! place (SPECIFICATION_QUESTIONS, "Where Rename Material lives"). The
//! menu's plain **Rename…** still changes only the group's label.
use crate::*;
use operandi_core::command_record::{Source, quote_text};
use operandi_core::material::RENAME_MATERIAL;
use operandi_core::shader_tree::{NodeId, NodeKind, TagMask, TagType};

pub(crate) struct RenameMaterialDialog {
    /// The material being renamed.
    old: String,
    document: DocumentToken,
    form: form::Dialog,
}

/// The menu item's name, also the dialog's title (UIC-81).
const TITLE: &str = "Rename Material…";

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
        (g.tag_type == TagType::Material && !operandi_core::material::is_default_name(tag))
            .then(|| tag.clone())
    }

    /// The menu item, on a Material Group's right-click menu only.
    pub(crate) fn rename_material_menu_item(&mut self, ui: &mut Ui, id: NodeId) {
        let Some(old) = self.group_material(id) else {
            return;
        };
        let response = ui.button(TITLE).on_hover_text(format!(
            "Rename {old} on its polygons, material masks and Material layer"
        ));
        self.help_region(response.rect, RENAME_MATERIAL);
        if response.clicked() {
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
        self.shading.rename_material = Some(RenameMaterialDialog {
            old,
            document: self.editor.identities.document_token(),
            form,
        });
    }

    /// One frame of the open dialog: OK renames, Cancel changes nothing.
    pub(crate) fn rename_material_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.shading.rename_material.take() else {
            return;
        };
        if dialog.document != self.editor.identities.document_token() {
            self.status = "Rename Material closed because the scene changed".into();
            return;
        }
        dialog.form.block_ok(
            self.editor
                .scene
                .check_material_rename(&dialog.old, dialog.form.values.text("name"))
                .err(),
        );
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => self.status = "Rename Material canceled".into(),
            form::Outcome::Ok => {
                // UIC-85/224: OK commits any pending field edit. Record its final
                // value and the original tag so the menu action can be replayed.
                let new = dialog.form.values.text("name").trim();
                let line = format!(
                    "{RENAME_MATERIAL} old:{} new:{}",
                    quote_text(&dialog.old),
                    quote_text(new)
                );
                if let Err(reason) = self.execute_reporting(Source::Menu, &line) {
                    dialog.form.error = Some(reason);
                    self.shading.rename_material = Some(dialog);
                } else {
                    self.status = format!("Rename Material: {} is now {new}", dialog.old);
                }
            }
            _ => self.shading.rename_material = Some(dialog),
        }
    }
}
