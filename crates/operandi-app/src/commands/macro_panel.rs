//! The macro recorder's strip beside the command entry (UIC-234, MAC-10)
//! and the Command History's Scripts tab, which lists the stored macros
//! (HIS-40). Both only run command lines (macro_ui.rs).
use crate::command_history_ui::TextCells;
use crate::macro_recorder::UiLines;
use crate::macro_store::Stored;
use crate::tree_list::{
    self, Cell, Column, Selected, TreeEvent, TreeHooks, TreeRow, TreeSpec, TreeState,
};
use crate::unavailable::Gate;
use crate::workbench::word;
use crate::*;
use operandi_core::Source;
use operandi_core::macro_file::run_line;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// One button of the strip.
const BUTTON: Vec2 = vec2(22., 20.);
/// Replay held this long asks for Replay Repeat.
const HOLD_SECONDS: f64 = 0.45;
/// How often the open Scripts tab looks at the Macros folder, which other
/// programs may change too.
const LOOK_AGAIN: Duration = Duration::from_secs(2);

/// A row of the Scripts tab: a stored macro by its place in the list, or
/// one of its commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Key {
    Macro(usize),
    Line(usize, usize),
}

#[derive(Default)]
pub(crate) struct Panel {
    /// The strip shows its buttons, not just the red circle.
    pub(crate) strip: bool,
    /// Replay's press has asked for Replay Repeat already.
    held: bool,
    tree: TreeState<Key>,
    /// The macros whose commands show.
    open: BTreeSet<String>,
    selected: Option<Key>,
    looked: Option<Instant>,
}

/// What a button of the strip draws. Placeholder icons until the icon
/// studio has them: record, macro options, script editor.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Glyph {
    Record,
    Stop,
    Replay,
    Options,
    Script,
}

impl Operandi {
    pub(crate) fn recorder_strip_width(&self, ui: &Ui) -> f32 {
        let buttons = if self.macros.panel.strip { 4. } else { 1. };
        buttons * (BUTTON.x + ui.spacing().item_spacing.x)
    }

    /// The red circle, or once it was clicked the recorder's buttons. A
    /// click in the command `entry` hides them again, for room to type.
    pub(crate) fn recorder_strip(&mut self, ui: &mut Ui, entry: &Response) {
        let recording = self.macros.recorder.on;
        if !self.macros.panel.strip {
            let tip = match recording {
                true => "A macro is being recorded. Click for the recorder's buttons",
                false => "Record a macro",
            };
            if strip_button(ui, Glyph::Record, recording, None)
                .on_hover_text(tip)
                .clicked()
            {
                self.macros.panel.strip = true;
            }
            return;
        }
        if entry.clicked() {
            self.macros.panel.strip = false;
        }
        let (glyph, tip) = match recording {
            true => (Glyph::Stop, "Stop recording"),
            false => (
                Glyph::Record,
                "Record a macro: every command you run joins it, until you click again",
            ),
        };
        if strip_button(ui, glyph, recording, None)
            .on_hover_text(format!("{tip}\nmacro.record"))
            .clicked()
        {
            self.execute("macro.record");
        }
        self.replay_button(ui);
        self.recorder_options(ui);
        if strip_button(ui, Glyph::Script, self.python.open, None)
            .on_hover_text("Open the Script Console\noperandi.python.console")
            .clicked()
        {
            self.execute("operandi.python.console");
        }
    }

    /// Replay; held down, Replay Repeat.
    fn replay_button(&mut self, ui: &mut Ui) {
        let state = self.line_state("macro.replayRecorded").unwrap_or_default();
        let why = state.unavailable;
        let button = strip_button(ui, Glyph::Replay, false, why.as_deref());
        let button = button.on_hover_text(
            "Replay the recorded macro. Hold for Replay Repeat\nmacro.replayRecorded",
        );
        if why.is_some() {
            return;
        }
        if button.is_pointer_button_down_on() {
            let since = ui.input(|i| {
                let from = i.pointer.press_start_time();
                from.map_or(0., |from| i.time - from)
            });
            if since < HOLD_SECONDS {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(HOLD_SECONDS - since));
            } else if !self.macros.panel.held {
                self.macros.panel.held = true;
                self.macro_ask_repeat();
            }
            return;
        }
        if button.clicked() && !self.macros.panel.held {
            self.execute("macro.replayRecorded");
        }
        self.macros.panel.held = false;
    }

    /// The Settings button's menu.
    fn recorder_options(&mut self, ui: &mut Ui) {
        let button =
            strip_button(ui, Glyph::Options, false, None).on_hover_text("Recorded macro options");
        egui::Popup::menu(&button).show(|ui| {
            for (label, line) in [
                ("Save Macro…", "macro.saveRecorded"),
                ("Store Macro…", "macro.storeRecorded"),
                ("Run Macro…", "operandi.macro.open"),
            ] {
                let state = self.line_state(line).unwrap_or_default();
                let item = ui.gated(state.unavailable.as_deref(), Button::new(label));
                if item.on_hover_text(line).clicked() {
                    self.execute(line);
                    ui.close();
                }
            }
            ui.separator();
            ui.label("Record interface commands");
            for mode in UiLines::ALL {
                let on = self.macros.recorder.ui_lines == mode;
                if ui.selectable_label(on, mode.label()).clicked() {
                    self.execute(&format!("macro.recordUICommands mode:{}", mode.id()));
                    ui.close();
                }
            }
        });
    }

    // ---------------------------------------------------------- Scripts

    /// The stored macros and their commands (HIS-40).
    pub(crate) fn scripts_tab(&mut self, ui: &mut Ui) {
        let panel = &mut self.macros.panel;
        if panel.looked.is_none_or(|at| at.elapsed() > LOOK_AGAIN) {
            panel.looked = Some(Instant::now());
            self.macros_reload();
        }
        let mut tree = std::mem::take(&mut self.macros.panel.tree);
        tree_list::tool_row(ui, &mut tree, true, |_, _| {});
        if self.macros.stored.is_empty() {
            ui.weak("No macros yet. Record one, then choose Store Macro… in its options.");
        }
        let spec = TreeSpec {
            id: "command-history-scripts",
            columns: vec![
                Column::name(),
                Column::value("Description", 220., "What the macro is for"),
            ],
            own_search: false,
            last_fills: true,
        };
        let (rows, cells) = self.script_rows(&spec);
        let mut hooks = ScriptRows {
            cells,
            chosen: None,
        };
        let mut editors = std::mem::take(&mut self.text_editors);
        let events = tree_list::show(ui, &spec, &mut tree, &rows, &mut hooks, &mut editors);
        self.text_editors = editors;
        self.macros.panel.tree = tree;
        if let Some((key, choice)) = hooks.chosen {
            self.script_row_choice(key, choice);
        }
        for event in events {
            self.script_row_event(event);
        }
    }

    fn script_rows(&self, spec: &TreeSpec) -> (Vec<TreeRow<Key>>, TextCells<Key>) {
        let panel = &self.macros.panel;
        let searching = panel.tree.search.active();
        let mut rows = Vec::new();
        let mut cells = TextCells::new();
        let mark = |row: &mut TreeRow<Key>, key| {
            if panel.selected == Some(key) {
                row.selected = Selected::Primary;
            }
        };
        for (m, stored) in self.macros.stored.iter().enumerate() {
            let key = Key::Macro(m);
            let open = searching || panel.open.contains(&stored.name);
            let mut row = TreeRow::new(key, 0, stored.name.clone(), spec.columns.len());
            row.disclosure = Some(open);
            row.renamable = true;
            row.cells[1] = Cell::Custom;
            row.tip = Some(format!("{} runs it", run_line(&stored.name)));
            mark(&mut row, key);
            rows.push(row);
            let description = stored.file.description.clone();
            cells.text.insert((key, 1), description);
            if !open {
                continue;
            }
            for (n, line) in stored.file.lines.iter().enumerate() {
                let key = Key::Line(m, n);
                let mut row = TreeRow::new(key, 1, line.text.clone(), spec.columns.len());
                row.renamable = true;
                mark(&mut row, key);
                rows.push(row);
            }
        }
        (rows, cells)
    }

    fn script_of(&self, key: Key) -> Option<(&Stored, Option<&str>)> {
        match key {
            Key::Macro(m) => Some((self.macros.stored.get(m)?, None)),
            Key::Line(m, n) => {
                let stored = self.macros.stored.get(m)?;
                Some((stored, Some(stored.file.lines.get(n)?.text.as_str())))
            }
        }
    }

    /// The line a click on a row puts in the entry and a double-click runs.
    fn script_line(&self, key: Key) -> Option<String> {
        let (stored, line) = self.script_of(key)?;
        Some(line.map_or_else(|| run_line(&stored.name), str::to_owned))
    }

    fn script_row_event(&mut self, event: TreeEvent<Key>) {
        match event {
            TreeEvent::Click { key, .. } => {
                let Some(line) = self.script_line(key) else {
                    return;
                };
                // Pick to Add takes the line (LAY-82).
                if self.workbench_pick_history(&line) {
                    return;
                }
                self.macros.panel.selected = Some(key);
                self.command = line;
            }
            TreeEvent::DoubleClick(key) => {
                if let Some(line) = self.script_line(key) {
                    self.execute_from(Source::Typed, &line);
                }
            }
            TreeEvent::Disclosure { key, .. } => {
                if let Some((stored, None)) = self.script_of(key) {
                    let name = stored.name.clone();
                    let open = &mut self.macros.panel.open;
                    if !open.remove(&name) {
                        open.insert(name);
                    }
                }
            }
            TreeEvent::Rename { key, name } => self.script_renamed(key, &name),
            _ => {}
        }
    }

    /// The text typed over a macro's name or one of its commands.
    fn script_renamed(&mut self, key: Key, text: &str) {
        let Some((stored, old)) = self.script_of(key) else {
            return;
        };
        let of = word(&stored.name);
        let line = match (key, old) {
            (Key::Line(_, n), Some(old)) if old != text => format!(
                "operandi.macro.setLine name:{of} line:{} text:{}",
                n + 1,
                word(text)
            ),
            (Key::Macro(_), _) if stored.name != text => {
                format!("operandi.macro.rename name:{of} to:{}", word(text.trim()))
            }
            _ => return,
        };
        self.execute(&line);
    }

    fn script_row_choice(&mut self, key: Key, choice: Choice) {
        let Some((stored, _)) = self.script_of(key) else {
            return;
        };
        let name = stored.name.clone();
        let of = word(&name);
        match (choice, key) {
            (Choice::Run, _) => {
                if let Some(line) = self.script_line(key) {
                    self.execute(&line);
                }
            }
            (Choice::Describe, _) => self.macro_ask_description(&name),
            (Choice::AddFromHistory, _) => {
                self.execute(&format!("operandi.macro.addFromHistory name:{of}"));
            }
            (Choice::Duplicate, _) => {
                self.execute(&format!("operandi.macro.duplicate name:{of}"));
            }
            (Choice::Save, _) => self.execute(&format!("operandi.macro.save name:{of}")),
            (Choice::MapToKey, _) => self.execute(&format!("script.mapKey hash:{of}")),
            (Choice::Delete, Key::Macro(_)) => {
                self.execute(&format!("operandi.macro.delete name:{of}"));
            }
            (Choice::Delete, Key::Line(_, n)) => self.execute(&format!(
                "operandi.macro.setLine name:{of} line:{} text:\"\"",
                n + 1
            )),
        }
    }
}

impl UiLines {
    fn label(self) -> &'static str {
        match self {
            UiLines::Automatic => "Automatic",
            UiLines::Always => "Always",
            UiLines::Never => "Never",
        }
    }
}

/// What a row's right-click menu can do, besides Rename.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Run,
    Describe,
    MapToKey,
    AddFromHistory,
    Duplicate,
    Save,
    Delete,
}

struct ScriptRows {
    cells: TextCells<Key>,
    chosen: Option<(Key, Choice)>,
}

impl TreeHooks<Key> for ScriptRows {
    fn cell(&mut self, ui: &mut Ui, column: usize, key: Key, rect: Rect) {
        self.cells.cell(ui, column, key, rect);
    }

    fn has_row_menu(&self, _: Key) -> bool {
        true
    }

    fn row_menu(&mut self, ui: &mut Ui, key: Key, rename: &mut dyn FnMut()) {
        let of_line = matches!(key, Key::Line(..));
        let (edit, choices): (_, &[_]) = if of_line {
            (
                "Edit Line",
                &[("Run Line", Choice::Run), ("Remove Line", Choice::Delete)],
            )
        } else {
            (
                "Rename",
                &[
                    ("Run", Choice::Run),
                    ("Describe…", Choice::Describe),
                    ("Map Script to Key…", Choice::MapToKey),
                    (
                        "Add Commands from Command History to Macro",
                        Choice::AddFromHistory,
                    ),
                    ("Duplicate Macro", Choice::Duplicate),
                    ("Save Macro…", Choice::Save),
                    ("Delete", Choice::Delete),
                ],
            )
        };
        if ui.button(edit).clicked() {
            rename();
            ui.close();
        }
        for (label, choice) in choices {
            if ui.button(*label).clicked() {
                self.chosen = Some((key, *choice));
                ui.close();
            }
        }
    }
}

/// A small flat button with a drawn picture.
fn strip_button(ui: &mut Ui, glyph: Glyph, on: bool, why: Option<&str>) -> Response {
    let button = Button::new("").min_size(BUTTON).selected(on);
    let response = ui.gated(why, button);
    let at = response.rect.center();
    let ink = match why {
        Some(_) => theme::weak_text().gamma_multiply(0.5),
        None => ui.style().interact(&response).text_color(),
    };
    let red = theme::error();
    let paint = ui.painter();
    let line = Stroke::new(1.3f32, ink);
    match glyph {
        Glyph::Record => {
            paint.circle_filled(at, 4.5, red);
        }
        Glyph::Stop => {
            paint.rect_filled(Rect::from_center_size(at, Vec2::splat(8.)), 1., red);
        }
        Glyph::Replay => {
            let points = [vec2(-3.5, -5.), vec2(5., 0.), vec2(-3.5, 5.)];
            let points = points.map(|p| at + p).to_vec();
            paint.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
        }
        Glyph::Options => {
            for y in [-4., 0., 4.] {
                paint.hline(at.x - 5. ..=at.x + 5., at.y + y, line);
            }
        }
        Glyph::Script => {
            let prompt = [vec2(-5., -4.), vec2(-1., 0.), vec2(-5., 4.)];
            paint.add(egui::Shape::line(prompt.map(|p| at + p).to_vec(), line));
            paint.hline(at.x + 1. ..=at.x + 6., at.y + 4., line);
        }
    }
    response
}
