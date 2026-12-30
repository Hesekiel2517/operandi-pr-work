//! The macro recorder (UIC-234, MAC-10..13): while it is on, every line a
//! person runs joins the recording as it was fired.
//!
//! It listens where the Command History writes its log, so a recorded line
//! is always one the History shows. Lines that a line runs itself, queries
//! and quiet lines never join. Undo takes the undone lines out again and
//! Redo puts them back: each line remembers the undo step that holds it.
use crate::{ActionContext, Falloff, MixMode, Symmetry};
use operandi_core::{Checkpoint, CommandClass, CommandRecord, Editor, Selection, command_registry};

/// How lines that only change the interface are recorded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UiLines {
    /// The command decides; none of ours asks to be recorded.
    #[default]
    Automatic,
    Always,
    Never,
}

impl UiLines {
    pub(crate) const ALL: [UiLines; 3] = [UiLines::Automatic, UiLines::Always, UiLines::Never];

    pub(crate) fn id(self) -> &'static str {
        match self {
            UiLines::Automatic => "automatic",
            UiLines::Always => "always",
            UiLines::Never => "never",
        }
    }
}

/// Where a recorded line's work is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// Undo doesn't reach it: it made no step.
    Free,
    /// In the open tool's session, whose step comes with its drop.
    /// `history_mark` was this when it ran.
    Session(u64),
    /// In the undo step with this mark.
    Step(u64),
    /// Undone inside the open tool.
    Undone,
}

#[derive(Clone, Debug)]
struct Line {
    text: String,
    time: f64,
    place: Place,
}

#[derive(Default)]
pub(crate) struct Recorder {
    pub(crate) on: bool,
    pub(crate) ui_lines: UiLines,
    lines: Vec<Line>,
    /// `Editor::history_mark` when it last looked.
    seen: u64,
    /// The tool settings when it last looked: their menus run no line.
    settings: Option<Settings>,
    /// The selection when it last looked: a click has no line.
    selection: Selection,
    /// The undo step on top when it last looked.
    newest: Option<u64>,
    /// The line that runs now joined the recording.
    took: bool,
    /// Undo steps that no line made, by name: the recording lacks them.
    missed: Vec<(u64, String)>,
}

impl Recorder {
    pub(crate) fn start(&mut self, editor: &Editor) {
        self.on = true;
        self.lines.clear();
        self.missed.clear();
        self.seen = editor.history_mark();
        self.settings = Some(Settings::of(editor));
        self.selection = editor.scene.selection.clone();
        self.newest = editor.history.undo.last().map(|step| step.mark);
    }

    /// Undo while it records takes lines out (MAC-13); from here on the
    /// recording stays as it is.
    pub(crate) fn stop(&mut self, open_tool_off: Option<String>, editor: &Editor) {
        self.on = false;
        self.lines.retain(|line| line.shows(editor));
        self.lines.extend(open_tool_off.map(|text| Line {
            text,
            time: f64::NAN,
            place: Place::Free,
        }));
        for line in &mut self.lines {
            line.place = Place::Free;
        }
    }

    /// `record` was added to the History log.
    pub(crate) fn note(&mut self, record: &CommandRecord, editor: &Editor) {
        if self.takes(record) {
            let line = self.line_of(record, editor);
            self.lines.push(line);
            self.took = true;
        }
        self.seen = editor.history_mark();
    }

    /// The tool that `before` closed, or that was dropped by itself: its
    /// line goes before the one that closed it, so a replay drops the tool
    /// and then goes on.
    pub(crate) fn note_tool_off(
        &mut self,
        off: &CommandRecord,
        before: &CommandRecord,
        editor: &Editor,
    ) {
        // Undo closed the tool: the lines that opened it are gone too.
        if !self.on || moves_undo(&before.line) {
            return;
        }
        let line = self.line_of(off, editor);
        let last = self.lines.len().checked_sub(1);
        match last.filter(|&i| self.lines[i].is(before)) {
            // The same thing twice.
            Some(at) if before.line == "tool.drop" => self.lines[at].text = line.text,
            Some(at) => self.lines.insert(at, line),
            None => self.lines.push(line),
        }
    }

    /// The open tool was dropped or canceled without a line.
    pub(crate) fn note_dropped(&mut self, off: &CommandRecord, editor: &Editor) {
        let canceled = self.lines.last().is_some_and(|l| l.place == Place::Undone);
        if self.on && !canceled {
            let line = self.line_of(off, editor);
            self.lines.push(line);
        }
        self.selection = editor.scene.selection.clone();
    }

    fn takes(&self, record: &CommandRecord) -> bool {
        let name = command_registry::find_line(&record.line).map_or("", |(e, _)| e.name);
        let kind = match record.class {
            CommandClass::Undoable | CommandClass::SideEffect => true,
            CommandClass::Ui => self.ui_lines == UiLines::Always,
            CommandClass::Quiet => false,
        };
        self.on && record.ok && kind && !RECORDER_LINES.contains(&name)
    }

    fn line_of(&self, record: &CommandRecord, editor: &Editor) -> Line {
        let holds = |records: &[CommandRecord]| {
            let same = |r: &CommandRecord| r.time == record.time && r.line == record.line;
            records.iter().any(same)
        };
        let history = &editor.history;
        let newest = history.undo.last();
        let place = match newest {
            _ if holds(&history.pending_records.0) => Place::Session(editor.history_mark()),
            Some(step) if editor.recorded_since(self.seen) || holds(&step.records.0) => {
                Place::Step(step.mark)
            }
            _ => Place::Free,
        };
        Line {
            text: record.line.clone(),
            time: record.time,
            place,
        }
    }

    /// The top-level line `ran` is done: follows the open tool's lines to
    /// the step its drop made, or out of the recording when Undo took them
    /// back (UIC-226 keeps a session's lines beside its tweaks).
    pub(crate) fn follow(&mut self, ran: &str, editor: &Editor) {
        if !self.on {
            return;
        }
        let undone = moves_undo(ran);
        let step = editor.history.undo.last().map(|step| step.mark);
        for line in &mut self.lines {
            let open = editor.history.pending_records.0.iter();
            let in_session = { open }.any(|r| line.is(r));
            line.place = match line.place {
                Place::Undone if in_session => Place::Session(editor.history_mark()),
                Place::Session(mark) if in_session => Place::Session(mark),
                Place::Session(_) if undone => Place::Undone,
                Place::Session(mark) => match step.filter(|&step| step > mark) {
                    Some(step) => Place::Step(step),
                    // Escape or Cancel: the tool's work is gone.
                    None if ran.is_empty() => Place::Undone,
                    None => Place::Free,
                },
                place => place,
            };
        }
        self.keep_newest(editor);
        self.seen = editor.history_mark();
        self.newest = step;
        // A recorded line's own settings come with it; those of a line that
        // isn't recorded (`Symmetry x` counts as interface) don't.
        if std::mem::take(&mut self.took) || undone {
            self.settings = Some(Settings::of(editor));
            self.selection = editor.scene.selection.clone();
        }
    }

    /// An Action Center, falloff or Symmetry chosen from its menu since it
    /// last looked: the line that chooses it again, or a mention that the
    /// recording lacks it.
    fn note_settings(&mut self, editor: &Editor) {
        let now = Settings::of(editor);
        let Some(before) = self.settings.replace(now.clone()) else {
            return;
        };
        for (was, is) in before.lines().into_iter().zip(now.lines()) {
            if !is.lines.is_empty() && is.lines != was.lines {
                self.lines.extend(is.lines.into_iter().map(|text| Line {
                    text,
                    time: f64::NAN,
                    place: Place::Free,
                }));
            } else if (is.changed)(&before, &now) {
                self.missed.push((0, is.name.into()));
            }
        }
    }

    /// What was clicked, lassoed or picked since it last looked. A drag that
    /// still selects, and an open tool, are waited for.
    fn note_selection(&mut self, editor: &Editor) {
        let busy = editor.selection_start.is_some() || editor.session.has_active_task();
        if busy || self.selection == editor.scene.selection {
            return;
        }
        let was = std::mem::replace(&mut self.selection, editor.scene.selection.clone());
        let newest = editor.history.undo.last();
        if newest.map(|step| step.mark) != self.newest && !editor.recorded_since(self.seen) {
            return; // Undo or Redo: the lines go and come with their steps.
        }
        let step = newest.filter(|step| step.mark > self.seen && step.records.0.is_empty());
        let place = step.map_or(Place::Free, |step| Place::Step(step.mark));
        match super::macro_selection::lines(&was, &editor.scene) {
            Some(lines) => self.lines.extend(lines.into_iter().map(|text| Line {
                text,
                time: f64::NAN,
                place,
            })),
            None => self.missed.push((0, "Selection".into())),
        }
    }

    /// Undo steps that came without a line since the recorder last looked:
    /// (mark, label).
    pub(crate) fn note_missed(&mut self, editor: &Editor) {
        if self.on {
            self.note_settings(editor);
            self.note_selection(editor);
        }
        if !self.on || !editor.recorded_since(self.seen) {
            return;
        }
        let new = editor.history.undo.iter().rev();
        let new = new.take_while(|step| step.mark > self.seen);
        let missed = new.filter(|step| step.records.0.is_empty() && !only_selects(step));
        self.missed
            .extend(missed.map(|step| (step.mark, step.label.clone())));
        self.seen = editor.history_mark();
    }

    /// MGP-06: as many lines as there may be undo steps.
    fn keep_newest(&mut self, editor: &Editor) {
        let most = editor.history.settings.max_undo_level.max(1);
        let mut excess = self.lines(editor).len().saturating_sub(most);
        self.lines.retain(|line| {
            let drop = excess > 0 && line.shows(editor);
            excess -= usize::from(drop);
            !drop
        });
    }

    /// Whether anything can be replayed or saved.
    pub(crate) fn is_empty(&self, editor: &Editor) -> bool {
        !self.lines.iter().any(|line| line.shows(editor))
    }

    /// The recorded lines, without the undone ones.
    pub(crate) fn lines(&self, editor: &Editor) -> Vec<String> {
        let shown = self.lines.iter().filter(|line| line.shows(editor));
        shown.map(|line| line.text.clone()).collect()
    }

    /// The names of the steps the recording lacks, without the undone ones.
    pub(crate) fn missing(&self, editor: &Editor) -> Vec<&str> {
        let still = self.missed.iter().filter(|(mark, _)| done(*mark, editor));
        still.map(|(_, label)| label.as_str()).collect()
    }
}

/// What the mode bar's menus set for every tool.
#[derive(Clone, PartialEq)]
struct Settings {
    context: ActionContext,
    falloffs: (Option<Falloff>, Vec<(Falloff, MixMode)>, MixMode),
    symmetry: Symmetry,
}

/// One of the settings: the lines that choose it again.
struct Setting {
    name: &'static str,
    lines: Vec<String>,
    changed: fn(&Settings, &Settings) -> bool,
}

impl Settings {
    fn of(editor: &Editor) -> Self {
        let mix = editor.spatial_falloff_mix;
        Self {
            context: editor.action_context,
            falloffs: (editor.spatial_falloff, editor.added_falloffs.clone(), mix),
            symmetry: editor.symmetry,
        }
    }

    fn lines(&self) -> [Setting; 3] {
        let context = match self.context.named_mode() {
            Some(mode) => vec![format!("action center {}", mode.phrase())],
            None => crate::view::action_center_menu::lines(&self.context),
        };
        let falloff = crate::workbench::falloff_line(self.falloffs.0.as_ref());
        let symmetry = crate::workbench::symmetry_line(self.symmetry.axis);
        [
            Setting {
                name: "Action Center",
                lines: context,
                changed: |a, b| a.context != b.context,
            },
            Setting {
                name: "Falloff",
                lines: falloff.map(str::to_owned).into_iter().collect(),
                changed: |a, b| a.falloffs != b.falloffs,
            },
            Setting {
                name: "Symmetry",
                lines: vec![symmetry.to_owned()],
                changed: |a, b| a.symmetry != b.symmetry,
            },
        ]
    }
}

/// The recorder's own commands never join a recording.
const RECORDER_LINES: &[&str] = &[
    "macro.record",
    "macro.recordUICommands",
    "macro.replayRecorded",
    "macro.saveRecorded",
    "macro.storeRecorded",
];

fn moves_undo(line: &str) -> bool {
    let name = command_registry::find_line(line).map_or("", |(e, _)| e.name);
    matches!(name, "app.undo" | "app.redo" | "cmds.undoTo")
}

/// Whether the step changed only what is selected.
fn only_selects(step: &Checkpoint) -> bool {
    let mut before = step.before.clone();
    before.selection = step.after.selection.clone();
    before == step.after
}

/// Whether the undo step `mark` is done. One the undo limit dropped is.
fn done(mark: u64, editor: &Editor) -> bool {
    let history = &editor.history;
    mark <= history.dropped_mark || history.undo.iter().rev().any(|step| step.mark == mark)
}

impl Line {
    fn is(&self, record: &CommandRecord) -> bool {
        self.time == record.time && self.text == record.line
    }

    fn shows(&self, editor: &Editor) -> bool {
        match self.place {
            Place::Free | Place::Session(_) => true,
            Place::Step(mark) => done(mark, editor),
            Place::Undone => false,
        }
    }
}
