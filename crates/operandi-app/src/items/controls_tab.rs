//! The Setup set's Controls tab (CONTROLS.md, CTL-01..19): the fields that
//! show and change the command region of the selected polygons, the Assign
//! window and the two switches. The other buttons are plain form buttons
//! (`toolbox.setup.controls.json`). Core's `command_regions.rs` does the
//! work; clicking and drawing are in `viewport/command_region_view.rs`.
use crate::command_handlers::{Commands, on_words};
use crate::form::{Row, rows};
use crate::items::rename_tab::word;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::command_regions::{COLOR, CommandRegion};
use operandi_core::command_runtime::{CommandState, StateHandler};

const ASSIGN: &str = "poly.pcrAssign";
const DISABLE: &str = "cmdRegions.disable";
const GESTURE: &str = "gesture.enable";
const NEED_POLYGONS: &str = "Select the polygons of the region in Polygons mode first";
const NEED_REGION: &str = "Select polygons of one command region first";

/// The tab's state, kept while the app runs; not saved with the scene.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ControlsTab {
    /// Disable Command Regions (CTL-13).
    pub disabled: bool,
    /// The Command Region tool (CTL-14).
    pub tool: bool,
    /// The region the fields were filled from, and what is typed in them.
    shown: Option<CommandRegion>,
    typed: Option<CommandRegion>,
}

impl Default for ControlsTab {
    fn default() -> Self {
        Self {
            disabled: false,
            tool: true,
            shown: None,
            typed: None,
        }
    }
}

/// The open Assign window and the items its Item To Select list names,
/// after (none).
pub(crate) struct AssignDialog {
    form: form::Dialog,
    items: Vec<u64>,
}

/// Three numbers as one word of a command line.
fn color_word(c: [f32; 3]) -> String {
    format!("\"{} {} {}\"", c[0], c[1], c[2])
}

fn item_word(item: Option<u64>) -> String {
    item.map_or_else(|| "none".to_owned(), |id| id.to_string())
}

/// The lines that turn region `from` into `to`, one per changed part.
fn changes(from: &CommandRegion, to: &CommandRegion) -> Vec<String> {
    let mut lines = Vec::new();
    if from.name != to.name {
        lines.push(format!("poly.pcrName name:{}", word(&to.name)));
    }
    if from.item != to.item {
        lines.push(format!("poly.pcrItemToSelect item:{}", item_word(to.item)));
    }
    if from.command != to.command {
        lines.push(format!("poly.pcrCommand cmd:{}", word(&to.command)));
    }
    if from.color != to.color {
        lines.push(format!("poly.pcrColor color:{}", color_word(to.color)));
    }
    lines
}

/// The command line the Assign window's values make.
fn assign_line(v: &form::Values, items: &[u64]) -> String {
    let item = (v.choice("item").checked_sub(1)).and_then(|n| items.get(n).copied());
    let color = v.colour("color").map(|c| c as f32);
    format!(
        "{ASSIGN} name:{} selItem:{} cmd:{} color:{}",
        word(v.text("name")),
        item_word(item),
        word(v.text("cmd")),
        color_word(color)
    )
}

/// What a switch's line asks for: a word after it, else the other state.
fn switched(rest: &str, now: bool) -> std::result::Result<bool, String> {
    let rest = rest.trim().to_ascii_lowercase();
    match rest.rsplit(':').next().unwrap_or_default().trim() {
        "" => Ok(!now),
        "true" | "on" | "1" => Ok(true),
        "false" | "off" | "0" => Ok(false),
        other => Err(format!("Say true or false, not {other}")),
    }
}

/// The Color row with its status circle against the start color.
fn color_row(ui: &mut Ui, value: &mut [f64; 3], tip: &str) {
    let default = COLOR.map(f64::from);
    rows::status(*value != default);
    let (rects, _) = rows::frame(ui, Some("Color"), tip);
    let row = Row::colour("color", "Color", default).tip(tip);
    let mut v = form::Value::Colour(*value);
    rows::field(ui, rects.field, &row, &mut v, false);
    if let form::Value::Colour(rgb) = v {
        *value = rgb;
    }
    if rows::take_reset() {
        *value = default;
    }
}

impl Operandi {
    fn has_region_polygons(&self) -> bool {
        let scene = &self.editor.scene;
        scene.selection.mode == Mode::Polygon
            && (scene.active_meshes().into_iter())
                .any(|id| !scene.selection.faces_of(id).is_empty())
    }

    /// Opens the Assign window; nothing changes before OK.
    fn ask_assign_region(&mut self) {
        if self.assign_region_dialog.is_some() {
            return;
        }
        if self.has_modal() {
            self.status = "Close the open dialog before Assign Command Region".into();
            return;
        }
        if !self.has_region_polygons() {
            self.status = NEED_POLYGONS.into();
            return;
        }
        let mut names = vec!["(none)"];
        let mut items = Vec::new();
        for item in self.editor.scene.items.iter() {
            names.push(&item.name);
            items.push(item.id);
        }
        let rows = vec![
            Row::text("name", "Name", "")
                .fresh()
                .tip("The region's name; a name this mesh already has joins that region"),
            Row::choice("item", "Item To Select", &names, 0)
                .fresh()
                .tip("The item a click on the region selects"),
            Row::text("cmd", "Command", "")
                .fresh()
                .tip("The command a click on the region runs, such as Rotate"),
            Row::colour("color", "Color", COLOR.map(f64::from))
                .tip("The color the region lights up in"),
        ];
        let form = self
            .form_dialog("Assign Command Region", rows)
            .focus("name");
        self.assign_region_dialog = Some(AssignDialog { form, items });
    }

    /// The open Assign window, once per frame.
    pub(crate) fn show_assign_region_dialog(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.assign_region_dialog.take() else {
            return;
        };
        match self.show_form(ctx, &mut dialog.form) {
            form::Outcome::Cancel => {
                self.status = "Assign Command Region canceled; nothing changed".into();
            }
            form::Outcome::Ok => {
                self.remember_form(&dialog.form);
                let line = assign_line(&dialog.form.values, &dialog.items);
                if let Err(e) = self.execute_reporting(self.history.ui_source, &line) {
                    dialog.form.error = Some(e);
                    self.assign_region_dialog = Some(dialog);
                }
            }
            _ => self.assign_region_dialog = Some(dialog),
        }
    }

    /// The `controls.region` widget: the picked region's Name, Item To
    /// Select, Command and Color.
    pub(crate) fn command_region_fields(&mut self, ui: &mut Ui) {
        let picked = self.editor.scene.picked_command_region().cloned();
        if picked != self.controls_tab.shown {
            self.controls_tab.typed = picked.clone();
            self.controls_tab.shown = picked;
        }
        let why = self.controls_tab.shown.is_none().then_some(NEED_REGION);
        let mut region = self
            .controls_tab
            .typed
            .clone()
            .unwrap_or_else(|| CommandRegion {
                name: String::new(),
                item: None,
                command: String::new(),
                color: COLOR,
            });
        let mut typing = false;
        ui.gated_ui(why, |ui| {
            rows::scope(ui, "command-region", |ui| {
                let tip = "The region's name; its other polygons go along";
                typing |= rows::text_d(ui, "Name", &mut region.name, "", tip).has_focus();
                self.region_item_row(ui, &mut region.item);
                let tip = "The command a click on the region runs, such as Rotate";
                typing |= rows::text_d(ui, "Command", &mut region.command, "", tip).has_focus();
                let mut color = region.color.map(f64::from);
                let tip = "The color the region lights up in";
                color_row(ui, &mut color, tip);
                region.color = color.map(|c| c as f32);
            });
        });
        if why.is_some() {
            return;
        }
        // A value runs once it is finished: the field left, the mouse up.
        let busy = typing || ui.input(|i| i.pointer.any_down());
        let lines = match &self.controls_tab.shown {
            Some(shown) if !busy => changes(shown, &region),
            _ => Vec::new(),
        };
        self.controls_tab.typed = Some(region);
        if !lines.is_empty() {
            // Read back next frame, so a refused value shows the old one.
            self.controls_tab.shown = None;
            for line in lines {
                self.execute(&line);
            }
        }
    }

    /// Item To Select: any item of the scene, or none.
    fn region_item_row(&self, ui: &mut Ui, item: &mut Option<u64>) {
        let scene = &self.editor.scene;
        let shown = match *item {
            None => "(none)",
            Some(id) => scene.item(id).map_or("(missing)", |i| i.name.as_str()),
        };
        let label = "Item To Select";
        let row = crate::option_row::dropdown(ui, "command-region-item", label, shown, |ui| {
            let mut picked = None;
            if ui.selectable_label(item.is_none(), "(none)").clicked() {
                picked = Some(None);
            }
            for i in scene.items.iter() {
                if ui.selectable_label(*item == Some(i.id), &i.name).clicked() {
                    picked = Some(Some(i.id));
                }
            }
            picked
        });
        if let Some(picked) = row.inner {
            *item = picked;
        }
    }

    /// The `controls.selectByName` and `controls.clearByName` widgets: a
    /// button that lists the regions of the selected meshes.
    pub(crate) fn region_by_name(&mut self, ui: &mut Ui, clear: bool) {
        let scene = &self.editor.scene;
        let names: std::collections::BTreeSet<String> = (scene.active_meshes().into_iter())
            .filter_map(|id| scene.item(id))
            .flat_map(|item| &item.common.command_regions)
            .map(|region| region.name.clone())
            .collect();
        let (label, tip, start) = if clear {
            let tip = "Take a region off all its polygons";
            ("Clear by Name", tip, "item.pcrClear name:")
        } else {
            let tip = "Select all polygons of a region";
            ("Select by Name", tip, "item.pcrSelect mode:add name:")
        };
        let why = names
            .is_empty()
            .then_some("The selected mesh has no command regions");
        let mut line = None;
        ui.gated_ui(why, |ui| {
            let menu = ui.menu_button(label, |ui| {
                for name in &names {
                    if ui.button(name).clicked() {
                        line = Some(format!("{start}{}", word(name)));
                        ui.close_kind(egui::UiKind::Menu);
                    }
                }
            });
            menu.response.on_hover_text(tip);
        });
        if let Some(line) = line {
            self.execute(&line);
        }
    }

    fn region_switch(&mut self, which: &str, rest: &str) {
        let disable = which == DISABLE;
        let tab = &mut self.controls_tab;
        let on = if disable {
            &mut tab.disabled
        } else {
            &mut tab.tool
        };
        self.status = match switched(rest, *on) {
            Err(e) => e,
            Ok(to) => {
                *on = to;
                match (disable, to) {
                    (true, true) => "Command regions off: clicks are ordinary clicks",
                    (true, false) => "Command regions on",
                    (false, true) => "A click on a command region does only what the region does",
                    (false, false) => "A click on a command region also selects the mesh",
                }
                .into()
            }
        };
    }
}

pub(crate) fn register(r: &mut Commands) {
    // Bare, it opens its window.
    on_words(r, &[ASSIGN], |a, c| {
        if c.rest.trim().is_empty() {
            a.ask_assign_region();
        } else {
            a.headless_command(c.line);
        }
    });
    on_words(r, &[DISABLE, GESTURE], |a, c| {
        a.region_switch(c.entry.name, c.rest);
    });
    let answers: [(&str, StateHandler<Operandi>); 3] = [
        (ASSIGN, |a, _| {
            let mut state =
                CommandState::unless((!a.has_region_polygons()).then_some(NEED_POLYGONS));
            state.on = a.assign_region_dialog.is_some();
            state
        }),
        (DISABLE, |a, _| CommandState::lit(a.controls_tab.disabled)),
        (GESTURE, |a, _| CommandState::lit(a.controls_tab.tool)),
    ];
    for (name, state) in answers {
        r.answer(name, state).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[cfg(test)]
#[path = "controls_tab_tests.rs"]
mod tests;
