//! What Find lists beside Operandi's own buttons and menu entries:
//! everything the kits that are on add, the falloffs, and the live lists
//! the menus show (panels, windows, layouts, open and recent files). It is
//! gathered each time Find opens, so a kit's rows go with the kit.
use super::catalog::{CommandRow, Gather, Modes};
use crate::icons::Icon;
use crate::menu_forms::{LISTS, ListEntry};
use crate::*;
use operandi_core::{kit_commands, kit_tools};
use std::collections::HashSet;

/// The live lists Find shows, in order, and what it calls an entry of each.
const LISTED: [(&str, &str); 6] = [
    ("panels", "Panel"),
    ("palettes", "Window"),
    ("layouts", "Layout"),
    ("scenes", "Open Scene"),
    ("recentScenes", "Recent Scene"),
    ("recentProjects", "Recent Project"),
];

/// A row for `line` that works in every mode and has no key or icon.
fn row(name: &str, place: String, line: String) -> CommandRow {
    CommandRow {
        name: name.trim_end_matches('…').to_owned(),
        place,
        keys: line.clone(),
        line,
        icon: None,
        picture: None,
        modes: Modes::EVERY,
        tab_mode: None,
        infers: false,
        starts_tool: false,
        window: false,
    }
}

/// `bevelKit.insetFlip` as "Inset Flip", for a command without a label.
fn title(name: &str) -> String {
    crate::anim::channels_list_ui::title_case(name.rsplit('.').next().unwrap_or(name))
}

impl Operandi {
    /// The kits' own: buttons, menu entries and tools first, as they carry
    /// the names and pictures their makers chose, then the commands that
    /// sit on none, the falloffs and the Mesh Stack steps.
    pub(super) fn gather_kits(&self, out: &mut Gather) {
        for kit in self.forms.kit_forms() {
            let from = out.rows.len();
            if let Some(form) = self.forms.get(&kit.form.id) {
                self.gather_form(out, form, form, 0);
            }
            for row in &mut out.rows[from..] {
                row.place.clone_from(&kit.kit_name);
            }
        }
        for entry in self.kit_menu_entries() {
            if let Some(label) = entry.decl.segments().last() {
                let line = entry.decl.command.trim().to_owned();
                let mut row = row(label, self.kit_ui.name_of(&entry.kit), line);
                row.picture = self.line_picture(&row.line);
                self.add_kit_row(out, row);
            }
        }
        for kit in kit_commands::kit_commands(&self.editor) {
            let label = kit.decl.label.clone();
            let name = label.unwrap_or_else(|| title(&kit.decl.name));
            let row = row(&name, kit.kit_name.clone(), kit.decl.name.clone());
            self.add_kit_row(out, row);
        }
        for (line, label) in self.kit_ui.lone_python_commands() {
            let kit = line.split('.').next().unwrap_or_default();
            let row = row(label, self.kit_ui.name_of(kit), line.clone());
            self.add_kit_row(out, row);
        }
        for falloff in crate::deformers::kit_falloff_panel::kinds() {
            let info = falloff.info();
            let place = format!("Falloff, {}", info.kit_name);
            let mut row = row(&info.decl.label, place, format!("Falloff {}", info.name));
            row.icon = Some(Icon::Falloff);
            self.add_kit_row(out, row);
        }
        for step in crate::mesh_stack_ui::operator_catalog().entries {
            // `<kit>.<name>.item`. A kit's steps stay known after it goes
            // off, for the scenes that hold them.
            let kit = step.id.split('.').next().unwrap_or_default();
            if self.kit_ui.panel_kits.contains(kit) {
                let place = format!("Mesh Stack, {}", self.kit_ui.name_of(kit));
                let mut row = row(
                    &step.label,
                    place,
                    format!("meshop.create type:{}", step.id),
                );
                row.icon = step.icon.or(Some(Icon::ListMeshStack));
                self.add_kit_row(out, row);
            }
        }
    }

    /// A command that only answers has nothing to pick.
    fn add_kit_row(&self, out: &mut Gather, row: CommandRow) {
        if !self.is_kit_query(&row.line) && self.line_state(&row.line).is_some() {
            out.add(row);
        }
    }

    /// The picture of the kit tool `line` starts.
    fn line_picture(&self, line: &str) -> Option<String> {
        let tool = line.split_whitespace().find(|w| kit_tools::is_name(w))?;
        let pictures = &self.kit_ui.tool_pictures;
        pictures.get(&tool.to_ascii_lowercase()).cloned()
    }

    /// The falloff types, which only the Falloff menu and a pie list.
    pub(super) fn gather_falloffs(&self, out: &mut Gather) {
        for (kind, _) in self.falloff_types() {
            let label = kind.label();
            let mut row = row(label, "Falloff".into(), format!("Falloff {label}"));
            row.icon = Some(Icon::Falloff);
            out.add(row);
        }
        out.add(row(
            "Clear Falloffs",
            "Falloff".into(),
            "Falloff none".into(),
        ));
    }

    /// The menus' live lists.
    pub(super) fn gather_lists(&self, out: &mut Gather) {
        // A panel is also in the windows list, where it floats.
        let mut panels = HashSet::new();
        for (source, place) in LISTED {
            let Some((_, _, entries)) = LISTS.iter().find(|(id, ..)| *id == source) else {
                continue;
            };
            for ListEntry {
                label, line, why, ..
            } in entries(self)
            {
                // The menus put the key after a tab.
                let name = label.split('\t').next().unwrap_or(&label);
                let taken = match source {
                    "panels" => !panels.insert(name.to_lowercase()),
                    "palettes" => panels.contains(&name.to_lowercase()),
                    _ => false,
                };
                // "No Recent Scenes" isn't one.
                if taken || why.is_some() {
                    continue;
                }
                let line = match source {
                    // Bare, the line would close an open window.
                    "palettes" => format!("{line} open:true"),
                    _ => line,
                };
                let mut row = row(name, place.into(), line);
                row.window = true;
                out.add(row);
            }
        }
    }
}
