//! Dynamic Toolbox (Jason, 2026-12-22, picked "+ New > Dynamic Toolbox"):
//! a toolbox form whose tools follow the selection mode. It starts with
//! one group per mode, each shown only in its mode (`operandi.mode.is`):
//! Vertices, Edges and Polygons hold the shipped Vertex, Edge and Polygon
//! tabs; Items starts empty for the user to fill. Each group is an
//! ordinary inline form, so the canvas, the In Mode picker and every edit
//! work on it as on any other; nothing here is special at run time.
//!
//! `operandi.panel.popover panel:form.<id>` opens one just right of the
//! pointer (panel_popover.rs). The shipped one, `toolbox.dynamic`, opens
//! on Ctrl+` (Jason, 2026-12-22; the Layouts pie moved to Ctrl+Alt+`).
use super::*;

/// The `preset:` word of `operandi.form.new` that makes one.
pub(crate) const PRESET: &str = "dynamic";
/// The shipped Dynamic Toolbox (`assets/forms/toolbox.dynamic.json`),
/// made the same way as a new one (`OPEN_LINE` names it).
#[cfg(test)]
pub(crate) const SHIPPED: &str = "toolbox.dynamic";
/// The line Ctrl+` runs: the shipped Dynamic Toolbox beside the pointer.
pub(crate) const OPEN_LINE: &str = "operandi.panel.popover panel:form.toolbox.dynamic";

/// Each group's name, its mode word and the shipped tab it starts with.
const MODES: [(&str, &str, Option<&str>); 4] = [
    ("Vertices", "vertex", Some("toolbox.vertex")),
    ("Edges", "edge", Some("toolbox.edge")),
    ("Polygons", "polygon", Some("toolbox.polygon")),
    ("Items", "item", None),
];

/// A new Dynamic Toolbox's controls: one group per selection mode.
pub(crate) fn controls() -> Vec<Control> {
    MODES
        .iter()
        .map(|(label, mode, tab)| {
            let group = Form {
                version: cf::FORM_VERSION,
                id: String::new(),
                label: (*label).to_owned(),
                style: Style::Vertical,
                icons: IconMode::default(),
                icon_size: IconSize::default(),
                exported: false,
                show_when: Some(format!("operandi.mode.is {mode}")),
                slot: None,
                columns: None,
                workbench: false,
                compact_keys: false,
                controls: tab
                    .map(|t| Control {
                        form: Some(FormRef::Id(t.to_owned())),
                        ..Default::default()
                    })
                    .into_iter()
                    .collect(),
            };
            Control {
                form: Some(FormRef::Inline(Box::new(group))),
                ..Default::default()
            }
        })
        .collect()
}

impl Operandi {
    /// The Inspector's Use It section (Jason, 2026-12-22: "load it into a
    /// tab on the tool bar OR float it"): add the form as a toolbox tab of
    /// a tool set or take it off, or float it beside the pointer.
    pub(super) fn form_use_section(&mut self, ui: &mut Ui, id: &str) {
        use crate::toolbox::{Category, ToolSet, form_for};
        let built_in = Category::ALL.iter().any(|c| form_for(*c) == id);
        if built_in {
            ui.weak("One of the toolbox's own tabs.");
        } else if self.is_user_tab(id) {
            if ui
                .button("Remove From Toolbox")
                .on_hover_text("Takes the tab off the toolbox; the form stays here")
                .clicked()
            {
                self.execute(&format!(
                    "{} form:{id}",
                    crate::window_layout::toolbox_user_tabs::REMOVE
                ));
            }
        } else {
            ui.menu_button("Add as Toolbox Tab ▸", |ui| {
                ui.weak("Show it as a tab of:");
                for set in ToolSet::ALL {
                    if ui.button(set.label()).clicked() {
                        self.execute(&format!(
                            "{} form:{id} set:{}",
                            crate::window_layout::toolbox_user_tabs::ADD,
                            word(set.label())
                        ));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text("Adds it after the set's own tabs");
        }
        if ui
            .button("Float It")
            .on_hover_text("Opens it beside the pointer, pinned so it stays")
            .clicked()
        {
            self.float_form(id);
        }
    }

    /// Opens form `id` as a pinned popover beside the pointer.
    pub(crate) fn float_form(&mut self, id: &str) {
        let panel = crate::panel_popover::PopPanel::Form(id.into());
        if !self.panel_popover_open(&panel) {
            self.execute(&panel.line());
        }
        if let Some(open) = self
            .panel_popovers
            .active
            .as_mut()
            .filter(|p| p.panel == panel)
        {
            open.pinned = true;
            open.opened_from = None;
        }
    }
}
