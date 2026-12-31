//! Running macros (UIC-233, UIC-236, MAC-01..05, MAC-30): `@{My Macro}`,
//! `@/path/to/file.lxm`, and the recording's replay.
//!
//! A macro runs its lines as typed lines run. They become one undo step;
//! when a line fails, or Escape is pressed, everything the macro did is
//! undone and the message names the line (DEV-4). A short macro is done
//! before its command returns. A longer one goes on for [`BUDGET`] a frame,
//! so the window stays alive and Escape works, and it waits for what a line
//! started: a script, a simulation, a dialog. A script or the MCP bridge
//! needs its answer at once, so there a macro runs to its end in one go and
//! such lines are refused.
use crate::macro_store;
use crate::*;
use operandi_core::macro_file::{self, MacroFile, MacroLine};
use operandi_core::{CommandClass, CommandRecord, Source, command_registry};
use std::time::{Duration, Instant};

type Outcome = std::result::Result<(), String>;

/// How long a frame spends on a macro's lines.
#[cfg(not(test))]
pub(crate) const BUDGET: Duration = Duration::from_millis(60);
/// Tests look at the result right away, also on a busy computer where a
/// short macro takes longer than a frame's time.
#[cfg(test)]
pub(crate) const BUDGET: Duration = Duration::from_secs(600);
/// How long a macro runs before its progress window shows.
pub(crate) const WINDOW_AFTER: Duration = Duration::from_millis(400);
/// Macros inside macros, so one that runs itself ends with a message.
const DEEPEST: usize = 16;
/// `open_dialog`'s name for a macro that isn't done yet.
pub(crate) const DIALOG_NAME: &str = "macro progress";

/// A macro, or one that a line of it runs.
struct Frame {
    name: String,
    lines: Vec<MacroLine>,
    next: usize,
    args: Vec<String>,
    /// How many more times to run it after this one (Replay Repeat).
    again: usize,
}

/// What the line that ran last started and the next one waits for.
enum Wait {
    Script,
    Simulate,
    /// A dialog: the undo mark when it opened, and whether closing it
    /// without a change is a refusal.
    Dialog {
        mark: u64,
        must_change: bool,
    },
}

/// A macro that is running.
pub(crate) struct Run {
    /// The macro and the ones inside it that are open now.
    frames: Vec<Frame>,
    label: String,
    /// The undo history and the scene it began in.
    mark: u64,
    scene: u64,
    selection: operandi_core::Selection,
    /// It went to another scene: what it did before stays there.
    left_a_scene: bool,
    /// The undo group around it (a script's), which its steps join.
    outer_group: Option<u64>,
    wait: Option<Wait>,
    /// Its record while it is parked between frames.
    record: Option<CommandRecord>,
    /// Its command has returned: the record is finished here, not there.
    went_on: bool,
    started: Instant,
    /// May go on over several frames.
    patient: bool,
    stop: bool,
}

impl crate::macro_ui::Macros {
    /// A macro goes on over frames, so the window takes no other work. A
    /// dialog that one of its lines opened does.
    pub(crate) fn blocks_input(&self) -> bool {
        let waits = |run: &Run| matches!(run.wait, Some(Wait::Dialog { .. }));
        self.run.as_deref().is_some_and(|run| !waits(run))
    }
}

/// Whether `line` is a command that runs a macro.
pub(crate) fn runs_macro(line: &str) -> bool {
    let commands = ["macro.replayRecorded", "macro.run", "macro.runFile"];
    is_macro_line(line) || commands.contains(&command_name(line))
}

/// Whether `line` is an `@` line. Registry names win: some start with `@`.
pub(crate) fn is_macro_line(line: &str) -> bool {
    line.trim_start().starts_with('@') && command_registry::find_line(line).is_none()
}

/// The registry's name of the command `line` runs.
fn command_name(line: &str) -> &'static str {
    command_registry::find_line(line).map_or("", |(entry, _)| entry.name)
}

impl Frame {
    /// "line 4 of My Macro", for the line that ran last.
    fn place(&self) -> String {
        let line = &self.lines[self.next.saturating_sub(1)];
        format!("line {} of {}", line.number, self.name)
    }
}

impl Operandi {
    /// Runs one line, a macro's or any other.
    pub(crate) fn run_line(&mut self, text: &str) {
        if !is_macro_line(text) {
            return self.execute_line(text);
        }
        match self.macro_of_line(text) {
            Ok(frame) => self.macro_start(frame),
            Err(e) => self.refuse(&e),
        }
    }

    /// The macro an `@` line names, read from its file.
    fn macro_of_line(&self, line: &str) -> std::result::Result<Frame, String> {
        let (name, args) = macro_file::split_run_line(line).ok_or("Not a macro line")??;
        let path = if macro_store::is_path(&name) {
            PathBuf::from(&name)
        } else {
            macro_store::find(&self.environment.paths().macros(), &name)
                .ok_or_else(|| format!("No macro is called {name}"))?
        };
        let file = macro_store::read(&path)?;
        let shown = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        let name = shown.unwrap_or(name);
        // MGP-70. Too few are found at the line that lacks one.
        let takes = macro_file::arguments(&file.lines);
        if args.len() > takes {
            let given = args.len();
            return Err(match takes {
                0 => format!("The macro {name} takes no arguments, {given} given"),
                _ => format!("The macro {name} takes {takes} at most, {given} given"),
            });
        }
        Ok(Frame::new(name, file, args))
    }

    /// Runs `file` as the macro `name`, `count` times over (the
    /// recording's replay). All of it is one undo step (UIC-227).
    pub(crate) fn macro_play(&mut self, name: &str, file: MacroFile, count: usize) {
        let mut frame = Frame::new(name.to_owned(), file, Vec::new());
        frame.again = count.saturating_sub(1);
        self.macro_start(frame);
    }

    /// A macro begins with no tool on, so that its undo step holds only
    /// what it did, and undoing it keeps the open tool's work. A recording
    /// begins the same way, so that it replays as it was made (MGP-Q01).
    pub(crate) fn drop_tool_before_macro(&mut self, line: &str) {
        let starts = command_name(line) == "macro.record" && !self.macros.recorder.on;
        if (runs_macro(line) || starts)
            && self.macros.nested == 0
            && self.editor.session.has_active_task()
        {
            let tool = self.history_tool();
            let _ = self.execute_reporting(Source::Macro, "tool.drop");
            self.macros.tool_after = tool.filter(|_| !starts);
        }
    }

    /// MGP-81: the tool that was on when the macro began is on again, with
    /// its values from the start, unless the macro used a tool itself.
    pub(crate) fn macro_tool_again(&mut self) {
        if self.macros.run.is_some() || self.macros.nested > 0 {
            return;
        }
        let Some(tool) = self.macros.tool_after.take() else {
            return;
        };
        if !self.editor.session.has_active_task() {
            let (said, failed) = (self.status.clone(), self.last_failure.take());
            let _ = self.execute_reporting(Source::Macro, &format!("tool.set {tool} on"));
            (self.status, self.last_failure) = (said, failed);
        }
    }

    fn macro_start(&mut self, frame: Frame) {
        if self.macros.nested == 0 && self.editor.session.has_active_task() {
            return self.refuse("Drop the active tool before running a macro");
        }
        if self.macros.nested >= DEEPEST {
            return self.refuse(TOO_DEEP);
        }
        let patient = self.macros.nested == 0 && self.history.waits_for_nobody();
        if patient && self.macros.run.is_some() {
            return self.refuse("A macro is already running");
        }
        let run = Run {
            label: format!("Macro {}", frame.name),
            frames: vec![frame],
            mark: self.editor.history_mark(),
            scene: self.scenes.active_tab().id,
            selection: self.editor.scene.selection.clone(),
            left_a_scene: false,
            outer_group: self.editor.history.open_group,
            wait: None,
            record: None,
            went_on: false,
            started: Instant::now(),
            patient,
            stop: false,
        };
        self.macro_go_on(run);
    }

    /// Runs `run` until it ends or its time for this frame is up.
    fn macro_go_on(&mut self, mut run: Run) {
        let until = Instant::now() + self.macros.budget;
        let group = run.outer_group.or(Some(run.mark));
        self.editor.history.open_group = group;
        self.macros.nested += 1;
        let done = loop {
            if let Some(done) = self.macro_step(&mut run) {
                break Some(done);
            }
            if run.wait.is_some() || (run.patient && Instant::now() >= until) {
                break None;
            }
        };
        self.macros.nested -= 1;
        self.editor.history.open_group = run.outer_group;
        match done {
            Some(done) => self.macro_finish(run, done),
            None => {
                self.status = format!("{} is running", run.label);
                self.last_failure = None;
                run.record = self.history.running_record();
                self.macros.run = Some(Box::new(run));
            }
        }
    }

    /// The next line. `None` while the macro isn't done.
    fn macro_step(&mut self, run: &mut Run) -> Option<Outcome> {
        if let Some(wait) = run.wait.take() {
            match self.macro_waited(&wait, run.stop) {
                None => {
                    run.wait = Some(wait);
                    return None;
                }
                Some(Err(e)) if !run.stop => return Some(Err(self.macro_failure(run, &e))),
                Some(_) => {}
            }
        }
        if run.stop {
            return Some(Err(format!("{} was stopped", run.label)));
        }
        while let Some(frame) = run.frames.last_mut()
            && frame.next == frame.lines.len()
        {
            if frame.again == 0 || frame.lines.is_empty() {
                run.frames.pop();
            } else {
                frame.again -= 1;
                frame.next = 0;
            }
        }
        let Some(frame) = run.frames.last_mut() else {
            return Some(Ok(()));
        };
        let line = macro_file::fill_in(&frame.lines[frame.next].text, &frame.args);
        frame.next += 1;
        let ran = line.and_then(|line| self.macro_run_one(run, &line));
        ran.err().map(|e| Err(self.macro_failure(run, &e)))
    }

    fn macro_run_one(&mut self, run: &mut Run, line: &str) -> Outcome {
        if is_macro_line(line) {
            if run.frames.len() + self.macros.nested > DEEPEST {
                return Err(TOO_DEEP.into());
            }
            run.frames.push(self.macro_of_line(line)?);
            let cap = self.editor.history.settings.max_sub_commands;
            self.history.ran_part(line, cap);
            return Ok(());
        }
        self.macro_may_run(run, line)?;
        let mark = self.editor.history_mark();
        self.last_failure = None;
        self.execute_reporting(Source::Macro, line)?;
        if self.editor.session.has_active_task() {
            self.macros.tool_after = None;
        }
        self.macro_follow_scene(run);
        run.wait = self.macro_must_wait(line, mark);
        if run.wait.is_some() && !run.patient {
            return Err(
                "It has to wait here, which it can't when a script or a batch runs it".into(),
            );
        }
        Ok(())
    }

    /// Lines that would reach past the macro's own beginning, or can't be
    /// answered where it runs.
    fn macro_may_run(&self, run: &Run, line: &str) -> Outcome {
        let name = command_name(line);
        if name == "cmds.undoTo" {
            return Err("A macro can't move through the undo history".into());
        }
        if name == "app.undo" && self.editor.steps_since(run.mark) == 0 {
            return Err("The macro has nothing of its own to undo here".into());
        }
        if name.starts_with("operandi.python.") && !run.patient {
            return Err("A script can't start another script".into());
        }
        Ok(())
    }

    /// The scene the macro works in now. Undo is each scene's own, so what
    /// it did in another one stays there.
    fn macro_follow_scene(&mut self, run: &mut Run) {
        let scene = self.scenes.active_tab().id;
        if scene == run.scene && self.editor.history_mark() >= run.mark {
            return;
        }
        let left = self.scenes.tabs.iter_mut().find(|t| t.id == run.scene);
        if let Some(state) = left.and_then(|t| t.parked.as_mut()) {
            state.editor.history.open_group = run.outer_group;
        }
        run.left_a_scene = true;
        self.macros.tool_after = None;
        run.scene = scene;
        run.mark = self.editor.history_mark();
        run.outer_group = self.editor.history.open_group;
        run.selection = self.editor.scene.selection.clone();
        self.editor.history.open_group = run.outer_group.or(Some(run.mark));
    }

    fn macro_must_wait(&mut self, line: &str, mark: u64) -> Option<Wait> {
        if self.python.running() || operandi_python::kit_jobs::waiting() {
            self.python.last = None;
            return Some(Wait::Script);
        }
        if self.physics_ask.waiting.is_some() || self.physics_ask.running {
            return Some(Wait::Simulate);
        }
        self.has_modal().then(|| Wait::Dialog {
            mark,
            must_change: operandi_core::command_record::class_of_line(line)
                == CommandClass::Undoable,
        })
    }

    /// How what `wait` names ended; `None` while it goes on.
    fn macro_waited(&mut self, wait: &Wait, stop: bool) -> Option<Outcome> {
        match wait {
            Wait::Script => {
                if self.python.running() || operandi_python::kit_jobs::waiting() {
                    if stop {
                        self.python_stop();
                    }
                    return None;
                }
                let failed = self.python.last.as_ref().filter(|last| !last.ok);
                Some(match failed {
                    Some(_) => Err(self.status.clone()),
                    None => Ok(()),
                })
            }
            Wait::Simulate => {
                if self.physics_ask.waiting.is_some() || self.physics_ask.running {
                    return None;
                }
                Some(
                    self.physics_ask
                        .ended
                        .take()
                        .map_or(Ok(()), |e| e.map(drop)),
                )
            }
            Wait::Dialog { mark, must_change } => {
                if self.has_modal() {
                    return None;
                }
                let answered = !must_change || self.editor.recorded_since(*mark);
                Some(answered.then_some(()).ok_or_else(|| "canceled".to_owned()))
            }
        }
    }

    /// The message for a line that failed, naming it and the lines of the
    /// macros around it (MAC-03).
    fn macro_failure(&self, run: &Run, e: &str) -> String {
        let places: Vec<String> = run.frames.iter().rev().map(Frame::place).collect();
        format!("{} stopped at {}: {e}", run.label, places.join(", "))
    }

    fn macro_finish(&mut self, run: Run, done: Outcome) {
        match done {
            Ok(()) => {
                if self.editor.steps_since(run.mark) > 0 {
                    operandi_core::command_exec::fold_steps(&mut self.editor, run.mark, &run.label);
                }
                self.last_failure = None;
                self.status = format!("{} finished", run.label);
            }
            Err(e) => {
                let all = self.macro_undo(&run);
                self.refuse(&match all {
                    true => format!("{e}. Everything it did was undone"),
                    false => format!("{e}. Some of what it did couldn't be undone and remains"),
                });
            }
        }
        let history = &mut self.editor.history;
        history.redo.retain(|step| step.mark <= run.mark);
        if run.went_on
            && let Some(record) = self.history.running_record()
        {
            self.history_finish_record(record, run.mark);
        }
    }

    /// Undoes everything since the macro began and forgets it, so Redo
    /// doesn't bring back half a macro. `false` when some of it remains.
    fn macro_undo(&mut self, run: &Run) -> bool {
        // Dropping an open tool makes its work a step, undone with the rest.
        // Undo can turn a tool on again, so it is dropped at the end too.
        self.macro_drop_tool();
        while self.editor.steps_since(run.mark) > 0 {
            let left = self.editor.steps_since(run.mark);
            self.execute_line("app.undo");
            if self.editor.session.has_active_task() {
                self.macro_drop_tool();
            }
            if self.editor.steps_since(run.mark) >= left {
                return false;
            }
        }
        if self.editor.history.dropped_mark > run.mark || run.left_a_scene {
            return false;
        }
        // Picking items makes no undo step.
        if self.editor.scene.selection != run.selection {
            self.editor.scene.selection = run.selection.clone();
        }
        true
    }

    fn macro_drop_tool(&mut self) {
        if self.editor.session.has_active_task() {
            self.execute_line("tool.drop");
        }
    }

    /// Once a frame: goes on with a macro that isn't done, and shows its
    /// progress window. Escape or Cancel stops it before the next line.
    pub(crate) fn macro_frame(&mut self, ctx: &Context) {
        let Some(mut run) = self.macros.run.take() else {
            return;
        };
        let long = run.started.elapsed() > WINDOW_AFTER;
        if long && !self.has_modal() && !run.stop {
            run.stop = macro_window(ctx, &run);
        }
        if run.stop
            && matches!(run.wait, Some(Wait::Simulate))
            && let Some(job) = crate::items::physics_ui::running_job(ctx)
        {
            self.cancel_simulation(&job);
        }
        run.went_on = true;
        self.history.resume_record(run.record.take());
        self.macro_go_on(*run);
        self.history.pause_record();
        if self.macros.run.is_some() {
            ctx.request_repaint();
        }
    }
}

const TOO_DEEP: &str = "Too many macros inside macros; does one run itself?";

impl Frame {
    fn new(name: String, file: MacroFile, args: Vec<String>) -> Self {
        Self {
            name,
            lines: file.lines,
            next: 0,
            args,
            again: 0,
        }
    }
}

/// The progress window; whether Cancel or Escape was pressed.
fn macro_window(ctx: &Context, run: &Run) -> bool {
    let Some(top) = run.frames.first() else {
        return false;
    };
    let count = top.lines.len().max(1);
    let window = crate::dialog_place::Progress {
        title: &run.label,
        fraction: Some(top.next as f32 / count as f32),
        stage: &format!("Line {} of {count}", top.next),
        note: "Cancel undoes everything the macro did",
        button: "Cancel",
        escape: true,
        no_cancel: None,
    };
    crate::dialog_place::progress(ctx, Id::new("Macro progress"), &window)
}
