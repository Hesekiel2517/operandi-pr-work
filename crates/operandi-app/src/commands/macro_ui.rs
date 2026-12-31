//! The macro commands (registry section `macros`): the recorder's own, and
//! the ones that keep, run and change stored macros. The strip beside the
//! command entry and the Scripts tab (macro_panel.rs) run these lines.
use crate::command_handlers::Commands;
use crate::macro_recorder::{Recorder, UiLines};
use crate::macro_store::{self, Stored};
use crate::workbench::{bound, word};
use crate::*;
use operandi_core::Source;
use operandi_core::command_runtime::CommandState;
use operandi_core::macro_file;
use std::path::Path;

type Said = std::result::Result<String, String>;

/// Most times Replay Repeat runs the recording in one go.
const MOST_REPEATS: f64 = 10_000.;

/// What the open macro dialog is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Store,
    FromHistory,
    Repeat,
    /// Of the macro named in `Macros::about`.
    Describe,
    /// For a button on the workbench `Macros::about`.
    Workbench,
}

/// The app's macro state: nothing here is saved with a scene (UIC-237).
pub(crate) struct Macros {
    pub(crate) recorder: Recorder,
    /// The macro that goes on over frames, and how deep in macros the line
    /// that runs now is (macro_run.rs).
    pub(crate) run: Option<Box<crate::macro_run::Run>>,
    pub(crate) nested: usize,
    /// The tool to turn on again after the macro (MGP-81).
    pub(crate) tool_after: Option<String>,
    /// A frame's time for a macro's lines; a test of that makes it shorter.
    pub(crate) budget: std::time::Duration,
    /// The Macros folder as last read.
    pub(crate) stored: Vec<Stored>,
    dialog: Option<(Ask, form::Dialog)>,
    /// The macro or the workbench the dialog is about.
    about: String,
    /// The Scripts tab and the recorder strip (macro_panel.rs).
    pub(crate) panel: crate::macro_panel::Panel,
}

impl Default for Macros {
    fn default() -> Self {
        Self {
            recorder: Recorder::default(),
            run: None,
            nested: 0,
            tool_after: None,
            budget: crate::macro_run::BUDGET,
            stored: Vec::new(),
            dialog: None,
            about: String::new(),
            panel: Default::default(),
        }
    }
}

impl Macros {
    pub(crate) fn asking(&self) -> bool {
        self.dialog.is_some()
    }
}

/// Every line these commands run through `macro_command`.
const LINES: &[&str] = &[
    "attr.formWorkbenchAddRecordedMacro",
    "macro.record",
    "macro.recordUICommands",
    "macro.replayRecorded",
    "macro.saveRecorded",
    "macro.storeRecorded",
    "macro.createFromHistory",
    "macro.run",
    "macro.runFile",
    "script.mapKey",
    "operandi.macro.addFromHistory",
    "operandi.macro.delete",
    "operandi.macro.describe",
    "operandi.macro.duplicate",
    "operandi.macro.open",
    "operandi.macro.rename",
    "operandi.macro.save",
    "operandi.macro.setLine",
];

/// The line between two drags of one transform tool (UIC-224): without it
/// the second drag's values would replace the first one's.
pub(crate) const NEXT_DRAG: &str = "operandi.tool.nextDrag";
/// The line for a click that puts the open tool's centre somewhere.
pub(crate) const PLACE_CENTRE: &str = "operandi.actionCenter.place";

/// `operandi.actionCenter.place`'s point, metres.
fn point(rest: &str) -> std::result::Result<DVec3, String> {
    let words = operandi_core::command_line::tokens(rest)?;
    let bound = operandi_core::command_args::bind(PLACE_CENTRE, &words, &["at"])?;
    let numbers = bound[0].unwrap_or_default().split_whitespace();
    let numbers: Vec<f64> = numbers.map_while(|n| n.parse().ok()).collect();
    match numbers[..] {
        [x, y, z] if x.is_finite() && y.is_finite() && z.is_finite() => Ok(DVec3::new(x, y, z)),
        _ => Err(format!(
            "{PLACE_CENTRE}: give at: three numbers, as at:{{0 1 0}}"
        )),
    }
}

pub(crate) fn register(r: &mut Commands) {
    crate::command_handlers::on_words(r, LINES, |a, c| {
        match a.macro_command(c.entry.name, c.rest) {
            Ok(said) if said.is_empty() => {}
            Ok(said) => a.status = said,
            Err(e) => a.refuse(&e),
        }
    });
    crate::command_handlers::on_words(r, &[NEXT_DRAG], |a, _| a.run(Command::CommitTransformStep));
    crate::command_handlers::on_words(r, &[PLACE_CENTRE], |a, c| match point(c.rest) {
        Ok(at) => a.run(Command::SetActionCenter(at)),
        Err(e) => a.refuse(&e),
    });
    let answer = |r: &mut Commands, name, state| {
        r.answer(name, state).unwrap_or_else(|e| panic!("{e}"));
    };
    answer(r, "macro.record", |a, _| {
        CommandState::lit(a.macros.recorder.on)
    });
    answer(r, "macro.recordUICommands", |a, c| {
        CommandState::lit(c.rest.trim().ends_with(a.macros.recorder.ui_lines.id()))
    });
    for name in [
        "macro.replayRecorded",
        "macro.saveRecorded",
        "macro.storeRecorded",
        "attr.formWorkbenchAddRecordedMacro",
    ] {
        answer(r, name, |a, _| {
            let empty = a.macros.recorder.is_empty(&a.editor);
            CommandState::unless(empty.then_some(NOTHING_RECORDED))
        });
    }
}

const NOTHING_RECORDED: &str = "Nothing is recorded yet; click Record and do something";

impl Operandi {
    fn macro_command(&mut self, name: &str, rest: &str) -> Said {
        match name {
            "macro.record" => self.macro_record(rest),
            "macro.recordUICommands" => self.macro_ui_lines(rest),
            "macro.replayRecorded" => self.macro_replay(rest),
            "macro.saveRecorded" => {
                let a = bound(name, rest, &["filename"])?;
                self.macro_save(a[0].as_deref())
            }
            "macro.storeRecorded" => {
                let a = bound(name, rest, &["name", "desc"])?;
                self.macro_end_recording();
                let lines = self.macro_recorded()?;
                self.macro_keep(Ask::Store, a, &lines)
            }
            "macro.createFromHistory" => {
                let a = bound(name, rest, &["name", "desc"])?;
                let lines = self.macro_history_lines()?;
                self.macro_keep(Ask::FromHistory, a, &lines)
            }
            "macro.run" => {
                let a = bound(name, rest, &["hash", "args"])?;
                self.macro_run_named(a[0].as_deref().ok_or("Give hash: (a stored macro)")?, &a[1])
            }
            "macro.runFile" => {
                let a = bound(name, rest, &["filename", "args"])?;
                let file = a[0].as_deref().ok_or("Give filename: (a macro file)")?;
                self.macro_run_file(Path::new(file), &a[1])
            }
            "script.mapKey" => {
                let a = bound(name, rest, &["hash"])?;
                let name = a[0].as_deref().ok_or("Give hash: (a stored macro)")?;
                self.macro_stored(name)?;
                self.map_command_to_key(&macro_file::run_line(name));
                Ok(String::new())
            }
            "operandi.macro.open" => self.macro_choose_file("macro.runFile", false),
            "attr.formWorkbenchAddRecordedMacro" => self.macro_to_workbench(rest),
            _ => self.macro_change_stored(name, rest),
        }
    }

    // --------------------------------------------------------- recorder

    /// `macro.record` with state: true or false, or on and off in turn
    /// without it (MGP-51).
    fn macro_record(&mut self, rest: &str) -> Said {
        let a = bound("macro.record", rest, &["state"])?;
        let on = self.macros.recorder.on;
        let wanted = match a[0].as_deref() {
            None => !on,
            Some("?") => return Ok(u8::from(on).to_string()),
            Some(state) => operandi_core::command_args::boolean("state", state)?,
        };
        Ok(match (on, wanted) {
            (false, true) => {
                self.macros.recorder.start(&self.editor);
                "Recording a macro".into()
            }
            (true, false) => self.macro_stop_recording(),
            (true, true) => "Already recording; it goes on".into(),
            (false, false) => "Nothing is being recorded".into(),
        })
    }

    /// Saving, storing or replaying ends the recording first (MGP-51).
    fn macro_end_recording(&mut self) {
        if self.macros.recorder.on {
            self.macro_stop_recording();
        }
    }

    fn macro_stop_recording(&mut self) -> String {
        // MGP-55: a tool that stays on gets its last line all the same, so
        // that a replay ends as it should.
        let open = self
            .history_tool()
            .map(|tool| format!("tool.set {tool} off"));
        let recorder = &mut self.macros.recorder;
        recorder.stop(open, &self.editor);
        let count = recorder.lines(&self.editor).len();
        let lines = if count == 1 { "line" } else { "lines" };
        let recorder = &self.macros.recorder;
        let missing = recorder.missing(&self.editor);
        match missing.as_slice() {
            [] => format!("Recorded {count} {lines}"),
            [first, ..] => format!(
                "Recorded {count} {lines}. Not in the macro, because Operandi can't record it yet: \
                 {first}{}",
                match missing.len() {
                    1 => String::new(),
                    n => format!(" and {} more", n - 1),
                }
            ),
        }
    }

    fn macro_ui_lines(&mut self, rest: &str) -> Said {
        let a = bound("macro.recordUICommands", rest, &["mode"])?;
        let given = a[0].as_deref().unwrap_or_default().to_ascii_lowercase();
        if given == "?" {
            return Ok(self.macros.recorder.ui_lines.id().into());
        }
        // MGP-84: `auto`, or the choice's number.
        let named = |(i, m): &(usize, UiLines)| {
            m.id() == given || i.to_string() == given || (*i == 0 && given == "auto")
        };
        let mode = UiLines::ALL.into_iter().enumerate().find(named);
        let (_, mode) = mode.ok_or("Use automatic, always or never")?;
        self.macros.recorder.ui_lines = mode;
        Ok(format!("Interface commands are recorded: {}", mode.id()))
    }

    fn macro_recorded(&self) -> std::result::Result<Vec<String>, String> {
        let lines = self.macros.recorder.lines(&self.editor);
        (!lines.is_empty())
            .then_some(lines)
            .ok_or_else(|| NOTHING_RECORDED.to_owned())
    }

    fn macro_replay(&mut self, rest: &str) -> Said {
        let a = bound("macro.replayRecorded", rest, &["count"])?;
        let count = a[0].as_deref().unwrap_or("1").trim().parse::<usize>();
        let most = MOST_REPEATS as usize;
        let count = count
            .ok()
            .filter(|n| (1..=most).contains(n))
            .ok_or_else(|| format!("count: must be a whole number from 1 to {most}"))?;
        self.macro_end_recording();
        let lines = self.macro_recorded()?;
        let text = macro_file::write_recorded("", lines.iter().map(String::as_str));
        self.macro_play("Recorded", macro_file::parse(&text)?, count);
        Ok(String::new())
    }

    fn macro_save(&mut self, path: Option<&str>) -> Said {
        self.macro_end_recording();
        let lines = self.macro_recorded()?;
        let Some(path) = path.map(str::trim).filter(|p| !p.is_empty()) else {
            return self.macro_choose_file("macro.saveRecorded", true);
        };
        let path = crate::settings::input_map_files::expand_home(path);
        let text = macro_file::write_recorded("", lines.iter().map(String::as_str));
        macro_store::write(&path, &text)?;
        self.macros_reload();
        Ok(format!("Saved the macro in {}", path.display()))
    }

    // ---------------------------------------------------------- running

    pub(crate) fn macro_run_file(&mut self, path: &Path, args: &Option<String>) -> Said {
        let path = crate::settings::input_map_files::expand_home(&path.to_string_lossy());
        // A bare file name is a file here, not a stored macro (MGP-05).
        let path = std::path::absolute(&path).unwrap_or(path);
        self.macro_run_named(&path.to_string_lossy(), args)
    }

    fn macro_run_named(&mut self, name: &str, args: &Option<String>) -> Said {
        let args = args.as_deref().unwrap_or_default();
        self.run_line(&format!("@{{{name}}} {args}"));
        // `run_line` reports for itself.
        match &self.last_failure {
            Some(e) => Err(e.clone()),
            None => Ok(String::new()),
        }
    }

    /// Asks for a macro file, to save one or to open one, and then runs
    /// `line` with it.
    fn macro_choose_file(&mut self, line: &str, save: bool) -> Said {
        let folder = self.macros_folder();
        let name = save.then(|| format!("Macro.{}", macro_file::EXTENSION));
        let asked = self.choose(
            crate::file_chooser::Choose::MacroFile { folder, name },
            crate::file_chooser::Purpose::Macro(line.to_owned()),
        );
        asked
            .then(String::new)
            .ok_or_else(|| format!("No file panel is available; use {line} filename:"))
    }

    /// The file panel's answer: `line` with the chosen file.
    pub(crate) fn macro_file_chosen(&mut self, line: &str, path: &Path) {
        let line = format!("{line} filename:{}", word(&path.to_string_lossy()));
        self.execute_from(Source::Button, &line);
    }

    // ----------------------------------------------------------- stored

    /// The Macros folder, made when it is missing.
    fn macros_folder(&self) -> PathBuf {
        let folder = self.environment.paths().macros();
        let _ = std::fs::create_dir_all(&folder);
        folder
    }

    pub(crate) fn macros_reload(&mut self) {
        self.macros.stored = macro_store::list(&self.environment.paths().macros());
    }

    fn macro_stored(&self, name: &str) -> std::result::Result<PathBuf, String> {
        macro_store::find(&self.environment.paths().macros(), name)
            .ok_or_else(|| format!("No macro is called {name}"))
    }

    /// Stores `lines` under the name in `a`, or asks for it first.
    fn macro_keep(&mut self, ask: Ask, a: Vec<Option<String>>, lines: &[String]) -> Said {
        let Some(name) = a[0].as_deref() else {
            if !self.history.waits_for_nobody() {
                return Err("Give the macro a name:".into());
            }
            self.macro_ask(ask);
            return Ok(String::new());
        };
        macro_file::check_name(name)?;
        if self.macro_stored(name).is_ok() {
            return Err(format!("There already is a macro called {name}"));
        }
        let lines = lines.iter().map(String::as_str);
        let text = macro_file::write_recorded(a[1].as_deref().unwrap_or_default(), lines);
        let folder = self.environment.paths().macros();
        macro_store::write(&macro_store::path_for(&folder, name), &text)?;
        self.macros_reload();
        Ok(format!("Stored the macro {name}"))
    }

    /// The lines of the rows selected in the History tab, oldest first.
    fn macro_history_lines(&self) -> std::result::Result<Vec<String>, String> {
        let log = &self.history.log.records;
        let picked = self.history.picked.iter().filter_map(|&i| log.get(i));
        let lines: Vec<String> = picked.map(|r| r.line.clone()).collect();
        (!lines.is_empty()).then_some(lines).ok_or_else(|| {
            "Select lines in the Command History's History tab for Macro from History".into()
        })
    }

    fn macro_change_stored(&mut self, command: &str, rest: &str) -> Said {
        let second = match command {
            "operandi.macro.rename" => "to",
            "operandi.macro.describe" => "desc",
            "operandi.macro.setLine" => "line",
            "operandi.macro.duplicate" => "to",
            "operandi.macro.save" => "filename",
            _ => "",
        };
        let names = ["name", second, "text"];
        let takes = match command {
            "operandi.macro.delete" | "operandi.macro.addFromHistory" => 1,
            "operandi.macro.setLine" => 3,
            _ => 2,
        };
        let a = bound(command, rest, &names[..takes])?;
        let name = a[0].as_deref().ok_or("Give name: (a stored macro)")?;
        let path = self.macro_stored(name)?;
        let value = a.get(1).cloned().flatten();
        if command == "operandi.macro.save" && value.is_none() {
            return self.macro_choose_file(&format!("{command} name:{}", word(name)), true);
        }
        let value = || value.ok_or_else(|| format!("Give {second}:"));
        let said = match command {
            "operandi.macro.rename" => self.macro_rename(&path, name, &value()?)?,
            "operandi.macro.describe" => {
                let old = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                macro_store::write(&path, &macro_file::with_description(&old, &value()?))?;
                format!("Described the macro {name}")
            }
            "operandi.macro.setLine" => {
                set_line(&path, &value()?, a[2].as_deref().unwrap_or_default())?;
                format!("Changed the macro {name}")
            }
            "operandi.macro.duplicate" => {
                let folder = self.environment.paths().macros();
                let to = match a[1].clone() {
                    Some(to) => to,
                    None => free_name(&folder, name),
                };
                macro_file::check_name(&to)?;
                if self.macro_stored(&to).is_ok() {
                    return Err(format!("There already is a macro called {to}"));
                }
                copy(&path, &macro_store::path_for(&folder, &to))?;
                format!("Duplicated the macro {name} as {to}")
            }
            "operandi.macro.save" => {
                let to = crate::settings::input_map_files::expand_home(value()?.trim());
                copy(&path, &to)?;
                format!("Saved {}", to.display())
            }
            "operandi.macro.addFromHistory" => {
                let lines = self.macro_history_lines()?;
                add_lines(&path, &lines)?;
                format!("Lines added to the macro {name}: {}", lines.len())
            }
            _ => {
                std::fs::remove_file(&path).map_err(|e| format!("Couldn't delete {name}: {e}"))?;
                format!("Deleted the macro {name}")
            }
        };
        self.macros_reload();
        Ok(said)
    }

    fn macro_rename(&self, path: &Path, name: &str, to: &str) -> Said {
        macro_file::check_name(to)?;
        let new = macro_store::path_for(&self.environment.paths().macros(), to);
        // The same file when only the letters' case changes.
        let same = name.to_lowercase() == to.to_lowercase();
        if !same && self.macro_stored(to).is_ok() {
            return Err(format!("There already is a macro called {to}"));
        }
        std::fs::rename(path, new).map_err(|e| format!("Couldn't rename {name}: {e}"))?;
        Ok(format!("Renamed the macro {name} to {to}"))
    }

    /// Add Recorded Macro (MAC-40): keeps the recording, as a file or
    /// among the stored macros, and puts a button for it on a workbench.
    fn macro_to_workbench(&mut self, rest: &str) -> Said {
        const LINE: &str = "attr.formWorkbenchAddRecordedMacro";
        let a = bound(LINE, rest, &["asFile", "form", "filename", "name", "desc"])?;
        let as_file = operandi_core::command_args::boolean(
            "asFile",
            a[0].as_deref().ok_or("Give asFile: (true or false)")?,
        )?;
        let form = self.workbench_id(a[1].as_deref());
        self.macro_end_recording();
        self.macro_recorded()?;
        let (said, name, shown) = match (as_file, &a[2], &a[3]) {
            (true, None, _) => {
                let line = format!("{LINE} asFile:true form:{}", word(&form));
                return self.macro_choose_file(&line, true);
            }
            (true, Some(file), _) => {
                let said = self.macro_save(Some(file))?;
                let stem = Path::new(file.trim()).file_stem().unwrap_or_default();
                (said, file.trim(), stem.to_string_lossy().into_owned())
            }
            (false, _, None) => {
                self.macros.about = form;
                self.macro_ask(Ask::Workbench);
                return Ok(String::new());
            }
            (false, _, Some(name)) => {
                let lines = self.macro_recorded()?;
                let kept = vec![a[3].clone(), a[4].clone()];
                let said = self.macro_keep(Ask::Store, kept, &lines)?;
                (said, name.as_str(), name.clone())
            }
        };
        let control = crate::form::command_form::Control {
            command: Some(macro_file::run_line(name)),
            tooltip: format!("Runs the macro {shown}"),
            label: shown,
            ..Default::default()
        };
        let added = self.workbench_push(Some(&form), control)?;
        Ok(format!("{said}. {added}"))
    }

    // ---------------------------------------------------------- dialogs

    fn macro_ask(&mut self, ask: Ask) {
        use form::Row;
        let (title, rows) = match ask {
            Ask::Store | Ask::FromHistory | Ask::Workbench => (
                match ask {
                    Ask::Store => "Store Macro",
                    Ask::Workbench => "Add Recorded Macro",
                    _ => "Macro from History",
                },
                vec![
                    Row::text("name", "Name", "")
                        .fresh()
                        .tip("The macro then runs as @{name}"),
                    Row::text("desc", "Description", "")
                        .fresh()
                        .tip("Shown in the Command History's Scripts tab"),
                ],
            ),
            Ask::Describe => {
                let of = |m: &&Stored| m.name == self.macros.about;
                let now = self.macros.stored.iter().find(of);
                let now = now.map_or("", |m| m.file.description.as_str());
                (
                    "Describe Macro",
                    vec![Row::text("desc", "Description", now).fresh()],
                )
            }
            Ask::Repeat => (
                "Replay Repeat",
                vec![
                    Row::number("count", "Count", form::Unit::Count, 2.)
                        .range(1., MOST_REPEATS)
                        .tip(
                            "How many times to run the recorded macro; all of it is one undo step",
                        ),
                ],
            ),
        };
        let focus = match ask {
            Ask::Store | Ask::FromHistory | Ask::Workbench => "name",
            Ask::Repeat => "count",
            Ask::Describe => "desc",
        };
        let form = self.form_dialog(title, rows).focus_name(focus);
        self.macros.dialog = Some((ask, form));
    }

    /// Replay held down: asks how often (MAC-10).
    pub(crate) fn macro_ask_repeat(&mut self) {
        self.macro_ask(Ask::Repeat);
    }

    pub(crate) fn macro_ask_description(&mut self, name: &str) {
        self.macros.about = name.to_owned();
        self.macro_ask(Ask::Describe);
    }

    pub(crate) fn macro_dialog(&mut self, ctx: &Context) {
        let Some((ask, mut form)) = self.macros.dialog.take() else {
            return;
        };
        let names = matches!(ask, Ask::Store | Ask::FromHistory | Ask::Workbench);
        if names {
            let blank = form.values.text("name").trim().is_empty();
            form.block_ok(blank.then(|| "Type a name first".to_owned()));
        }
        match self.show_form(ctx, &mut form) {
            form::Outcome::Cancel => self.status = format!("{} canceled", form.title),
            form::Outcome::Ok => {
                self.remember_form(&form);
                let text = |key| word(form.values.text(key).trim());
                let kept = |command: &str| {
                    format!("{command} name:{} desc:{}", text("name"), text("desc"))
                };
                let line = match ask {
                    Ask::Store => kept("macro.storeRecorded"),
                    Ask::FromHistory => kept("macro.createFromHistory"),
                    Ask::Workbench => kept(&format!(
                        "attr.formWorkbenchAddRecordedMacro asFile:false form:{}",
                        word(&self.macros.about)
                    )),
                    Ask::Repeat => {
                        format!("macro.replayRecorded count:{}", form.values.number("count"))
                    }
                    Ask::Describe => format!(
                        "operandi.macro.describe name:{} desc:{}",
                        word(&self.macros.about),
                        text("desc")
                    ),
                };
                // A refused name keeps the dialog open to correct it.
                if let Err(e) = self.execute_dialog_line(&line)
                    && names
                {
                    form.error = Some(e);
                    self.macros.dialog = Some((ask, form));
                }
            }
            _ => self.macros.dialog = Some((ask, form)),
        }
    }
}

/// `name` with the first number that isn't taken: `Flip 2`.
fn free_name(folder: &Path, name: &str) -> String {
    let names = (2..).map(|n: usize| format!("{name} {n}"));
    { names }
        .find(|name| macro_store::find(folder, name).is_none())
        .unwrap_or_default()
}

/// Copies a macro's file as it is, comments included.
fn copy(from: &Path, to: &Path) -> std::result::Result<(), String> {
    let text = std::fs::read_to_string(from).map_err(|e| e.to_string())?;
    macro_store::write(to, &text)
}

/// Adds commands that ran to the end of the macro at `path`.
fn add_lines(path: &Path, lines: &[String]) -> std::result::Result<(), String> {
    let mut text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let added = macro_file::write_recorded("", lines.iter().map(String::as_str));
    text.push_str(added.split_once('\n').map_or("", |(_, lines)| lines));
    macro_store::write(path, &text)
}

/// Changes command `number` (from 1) of the macro at `path` in place, so
/// the comments of a macro written by hand stay; an empty `text` takes the
/// command out.
fn set_line(path: &Path, number: &str, text: &str) -> std::result::Result<(), String> {
    let file = macro_store::read(path)?;
    let line = number.trim().parse::<usize>().ok();
    let line = line
        .and_then(|n| file.lines.get(n.checked_sub(1)?))
        .ok_or_else(|| format!("The macro has no command {number}"))?;
    if text.contains(['\n', '\r']) || text.starts_with('#') {
        return Err("A macro's line is one command".into());
    }
    let old = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut lines: Vec<&str> = old.lines().collect();
    if text.trim().is_empty() {
        lines.remove(line.number - 1);
    } else {
        lines[line.number - 1] = text;
    }
    macro_store::write(path, &(lines.join("\n") + "\n"))
}
