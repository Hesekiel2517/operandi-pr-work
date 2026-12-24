//! Editing a Dynamic Toolbox where it sits, as a workbench (Jason,
//! 2026-12-24; UIC-212). Its Edit Toolbox button turns the popover into
//! the workbench's edit rows for the selection mode's group: Pick to Add,
//! drag to reorder, right-click for an item's properties.
//!
//! A new Dynamic Toolbox links the toolbox's own Vertex, Edge and Polygon
//! tabs. An edit here never reaches those: the first one swaps the
//! group's links for copies of what they hold ([`Operandi::own_group`]),
//! then changes the copy. Until then the group follows the shipped tabs.
//!
//! The edits are the `operandi.workbench.*` commands (workbench.rs). Given
//! the toolbox's id they act on the group showing now; the rows name
//! theirs by address (`toolbox.dynamic#1`, form/inline_path.rs).
use crate::form::command_form::{Control, End, Form, FormRef, IconMode, Style, Width};
use crate::form::inline_path as ip;
use crate::workbench::control_name;
use crate::*;

/// What a mode group's `showWhen` starts with.
const MODE_LINE: &str = "operandi.mode.is";

/// The mode group a control holds, if it is one.
fn mode_group(c: &Control) -> Option<&Form> {
    match c.form.as_ref()? {
        FormRef::Inline(group) => group
            .show_when
            .as_deref()
            .is_some_and(|l| l.trim_start().starts_with(MODE_LINE))
            .then_some(group.as_ref()),
        FormRef::Id(_) => None,
    }
}

impl Operandi {
    /// Whether `id` is a Dynamic Toolbox: a toolbox form holding groups
    /// that show by selection mode.
    pub(crate) fn is_mode_toolbox(&self, id: &str) -> bool {
        self.forms.get(id).is_some_and(|f| {
            !f.workbench
                && f.style == Style::Vertical
                && f.controls.iter().any(|c| mode_group(c).is_some())
        })
    }

    /// The addresses of the groups of `id` that show in this mode.
    fn shown_groups(&self, id: &str) -> Vec<String> {
        let Some(form) = self.forms.get(id) else {
            return Vec::new();
        };
        form.controls
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                mode_group(c)
                    .and_then(|g| g.show_when.as_deref())
                    .is_some_and(|l| self.line_enabled(l))
            })
            .map(|(i, _)| ip::child(id, i))
            .collect()
    }

    /// The group a workbench command on `id` changes: `id` itself when it
    /// is a group's address, else the first one showing. `None` when `id`
    /// isn't a Dynamic Toolbox's.
    pub(crate) fn edited_group(&self, id: &str) -> Option<std::result::Result<String, String>> {
        if !self.is_mode_toolbox(ip::root(id)) {
            return None;
        }
        if ip::is_inline(id) {
            return Some(Ok(id.to_owned()));
        }
        Some(
            self.shown_groups(id)
                .into_iter()
                .next()
                .ok_or_else(|| "This toolbox has no group for the current selection mode".into()),
        )
    }

    /// The group at address `id` with its links to other forms replaced
    /// by copies of what they hold, so a change stays in this toolbox. A
    /// plain vertical form's controls join the group one by one; any other
    /// form is copied whole. Forms a kit adds to a linked one (UIC-214)
    /// stay links.
    pub(crate) fn own_group(&self, id: &str) -> Option<Form> {
        let (root, places) = ip::split(id)?;
        if places.len() != 1 {
            return None;
        }
        let mut group = mode_group(self.forms.get(root)?.controls.get(places[0])?)?.clone();
        let link = |f: &Form| Control {
            form: Some(FormRef::Id(f.id.clone())),
            ..Default::default()
        };
        let mut own = Vec::with_capacity(group.controls.len());
        for control in std::mem::take(&mut group.controls) {
            let Some(FormRef::Id(linked)) = &control.form else {
                own.push(control);
                continue;
            };
            let Some(form) = self.forms.get(linked).filter(|f| f.slot.is_none()) else {
                own.push(control);
                continue;
            };
            own.extend(self.forms.slotted(linked, End::Head).into_iter().map(link));
            let plain = form.style == Style::Vertical
                && form.show_when.is_none()
                && form.icons == IconMode::default();
            if plain {
                own.extend(form.controls.iter().cloned());
            } else {
                let mut copy = form.clone();
                copy.id = String::new();
                copy.exported = false;
                own.push(Control {
                    form: Some(FormRef::Inline(Box::new(copy))),
                    ..control.clone()
                });
            }
            own.extend(self.forms.slotted(linked, End::Tail).into_iter().map(link));
        }
        group.controls = own;
        Some(group)
    }

    /// `control` as a Dynamic Toolbox holds it: buttons there always run
    /// the full width, and only a workbench draws Tool Properties rows.
    pub(crate) fn fit_mode_toolbox(control: &mut Control) -> std::result::Result<(), String> {
        if control.property.is_some() {
            return Err(
                "A Dynamic Toolbox holds buttons only; Tool Properties rows go on the Workbench tab"
                    .into(),
            );
        }
        control.width = Width::Normal;
        Ok(())
    }

    /// Edit Toolbox was turned on for `id`: it stays open while the user
    /// clicks elsewhere to pick (UIC-185).
    pub(crate) fn keep_edited_toolbox_open(&mut self) {
        if let Some(id) = self.workbench.editing.clone()
            && self.is_mode_toolbox(&id)
        {
            self.float_form(&id);
        }
    }

    /// Closing a Dynamic Toolbox ends its editing, and with it Pick to
    /// Add: nothing would show that clicks are being taken.
    pub(crate) fn end_edit_of_closed_toolbox(&mut self) {
        let Some(id) = self.workbench.editing.as_deref() else {
            return;
        };
        if self.is_mode_toolbox(id)
            && !self.panel_popover_open(&crate::panel_popover::PopPanel::Form(id.into()))
        {
            self.execute(&format!("operandi.workbench.edit on:false form:{id}"));
        }
    }

    /// A Dynamic Toolbox in its popover: Edit Toolbox (or the edit tools)
    /// over its tools (or the edit rows of the groups showing now).
    pub(crate) fn mode_toolbox_ui(&mut self, ui: &mut Ui, id: &str) {
        let editing = self.workbench.editing.as_deref() == Some(id);
        self.workbench_tools(ui, id, editing, false);
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !editing {
                    self.draw_form(ui, id);
                    return;
                }
                let groups = self.shown_groups(id);
                if groups.is_empty() {
                    ui.weak("No tools for this selection mode. The Form Editor can add a group.");
                }
                for group in groups {
                    if let Some(form) = self.own_group(&group) {
                        ui.weak(form.label);
                    }
                    self.workbench_edit_items(ui, &group, false);
                }
            });
    }

    /// An edit row's right-click menu: what a toolbox button shows. (The
    /// workbench's widths, toggle styles and custom pictures don't apply
    /// to a toolbox's rows.)
    pub(crate) fn toolbox_item_menu(
        &mut self,
        ui: &mut Ui,
        menu: Id,
        group: &str,
        index: usize,
        c: &Control,
    ) {
        self.menu_owned_input = true;
        // Esc cancels what is being typed (egui closes the menu).
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.workbench.drop_draft();
        }
        if c.command.is_some() || c.divider.is_some() {
            let label = crate::workbench::shown_label(c);
            self.menu_text(ui, menu, group, index, "label", "Label", &label);
        }
        if let Some(line) = c.command.clone() {
            self.menu_text(ui, menu, group, index, "tooltip", "Tooltip", &c.tooltip);
            self.menu_text(ui, menu, group, index, "command", "Command", &line);
        }
        if c.command.is_some() || c.divider.is_some() {
            ui.separator();
        }
        for (label, verb) in [("Duplicate", "duplicate"), ("Delete", "delete")] {
            if ui.button(label).clicked() {
                self.execute(&format!(
                    "operandi.workbench.{verb} index:{index} form:{group}"
                ));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Show in Form Editor").clicked() {
            // While the group is still a link, the row is the linked
            // form's, not the group's: show the group.
            let own = ip::split(group)
                .and_then(|(root, places)| ip::walk(self.forms.get(root)?, &places))
                .and_then(|f| f.controls.get(index))
                .is_some_and(|held| control_name(held) == control_name(c));
            let at = if own {
                format!(" index:{index}")
            } else {
                String::new()
            };
            self.execute(&format!("operandi.form.select form:{group}{at}"));
            ui.close();
        }
    }
}
