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
