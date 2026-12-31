//! Recording, replaying and storing macros (UIC-233..236, MAC-01..42,
//! MGP-01..09): one undo step, a failing line undoes everything, Escape
//! stops between lines, and a replayed drag gives the same mesh.
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::Source;
use operandi_core::macro_file::HEADER;
use std::time::Duration;

const SIZE: Vec2 = vec2(1440., 900.);

/// A box with its top polygon selected and an empty Macros folder.
fn app() -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![5].into();
    let _ = std::fs::remove_dir_all(a.environment.paths().macros());
    a
}

fn store(a: &Operandi, name: &str, lines: &[&str]) {
    let folder = a.environment.paths().macros();
    let text = format!("{HEADER}\n{}\n", lines.join("\n"));
    macro_store::write(&macro_store::path_for(&folder, name), &text).unwrap();
}

fn window(a: &mut Operandi) -> Context {
    let ctx = Context::default();
    theme::install(&ctx);
    draw(a, &ctx, SIZE, vec![]);
    ctx
}

fn escape() -> Event {
    Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn points(a: &Operandi) -> Vec<glam::DVec3> {
    a.editor.scene.active().unwrap().mesh.vertices.clone()
}

fn recorded(a: &Operandi) -> Vec<String> {
    a.macros.recorder.lines(&a.editor)
}

#[test]
fn a_macro_is_one_undo_step_with_its_lines_as_parts() {
    let mut a = app();
    store(
        &a,
        "Flip and part",
        &["poly.flip", "# why", "poly.setPart %1"],
    );
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    a.execute_from(Source::Typed, "@{Flip and part} \"My Road\"");
    assert_eq!(a.status, "Macro Flip and part finished");
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let step = a.editor.history.undo.last().unwrap();
    assert_eq!(step.label, "Macro Flip and part");
    let record = &step.records.0[0];
    assert_eq!(step.records.0.len(), 1);
    assert_eq!(record.line, "@{Flip and part} \"My Road\"");
    assert_eq!(record.sub, ["poly.flip", "poly.setPart name:\"My Road\""]);
    let after = a.editor.scene.clone();
    a.execute("app.undo");
    assert!(a.editor.scene == before);
    a.execute("app.redo");
    assert!(a.editor.scene == after);
}

#[test]
fn a_failing_line_undoes_the_whole_macro_and_is_named() {
    let mut a = app();
    store(
        &a,
        "Bad",
        &["poly.flip", "", "nosuch.command", "poly.setPart Road"],
    );
    a.execute("poly.setPart Before");
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.clone();
    a.execute("@Bad");
    assert!(a.editor.scene == before, "nothing stays (DEV-4)");
    assert!(
        a.editor.history.undo == steps,
        "the earlier step is as it was"
    );
    assert!(a.editor.history.redo.is_empty(), "nothing to redo");
    assert_eq!(
        a.status,
        "Macro Bad stopped at line 4 of Bad: Unknown command. Everything it did was undone"
    );
    let record = a.history.log.records.back().unwrap();
    assert!(!record.ok);
    // An argument the run didn't give stops it too.
    store(&a, "Bad", &["poly.flip", "poly.setPart %1"]);
    a.execute("@Bad");
    assert!(
        a.status.contains("line 3 of Bad: argument %1"),
        "{}",
        a.status
    );
    assert!(a.editor.scene == before);
}

#[test]
fn a_failed_macro_closes_the_tool_it_opened_and_keeps_picked_items() {
    let mut a = app();
    store(
        &a,
        "Bad",
        &[
            "tool.set TransformMove on",
            "tool.attr TransformMove X 1",
            "nosuch.command",
        ],
    );
    let before = a.editor.scene.clone();
    a.execute("@Bad");
    assert!(!a.editor.session.has_active_task());
    assert!(a.editor.scene == before, "{}", a.status);
    assert!(a.editor.history.redo.is_empty());
}

#[test]
fn an_open_tools_work_stays_when_a_macro_fails() {
    let mut a = app();
    store(&a, "Bad", &["poly.flip", "nosuch.command"]);
    a.execute("tool.set TransformMove on");
    a.execute("tool.attr TransformMove X 1");
    let moved = points(&a);
    a.execute("@Bad");
    assert!(points(&a) == moved, "the drag stays: {}", a.status);
    assert!(!a.editor.session.has_active_task());
    a.execute("app.undo");
    assert!(points(&a) != moved, "as its own undo step");
}

#[test]
fn macros_run_macros_and_one_that_runs_itself_stops() {
    let mut a = app();
    store(&a, "Outer", &["poly.flip", "@inner Road"]);
    store(&a, "Inner", &["poly.setPart %1", "%2"]);
    let steps = a.editor.history.undo.len();
    a.execute("@Outer");
    assert!(
        a.status
            .starts_with("Macro Outer stopped at line 3 of Inner, line 3 of Outer: argument %2"),
        "{}",
        a.status
    );
    store(&a, "Inner", &["poly.setPart %1"]);
    a.execute("@Outer");
    assert_eq!(a.editor.history.undo.len(), steps + 1, "{}", a.status);
    store(&a, "Itself", &["poly.flip", "@Itself"]);
    let before = a.editor.scene.clone();
    a.execute("@Itself");
    assert!(a.status.contains("Too many macros"), "{}", a.status);
    assert!(a.editor.scene == before);
    // In a batch it is one of the batch's lines.
    a.execute("cmds.batch c1:poly.flip c2:@Outer");
    assert_eq!(a.editor.history.undo.len(), steps + 2, "{}", a.status);
}

#[test]
fn a_long_macro_goes_on_over_frames_and_escape_undoes_it() {
    let mut a = app();
    let ctx = window(&mut a);
    store(&a, "Long", &["poly.flip"; 5]);
    let before = a.editor.scene.clone();
    let steps = a.editor.history.undo.len();
    a.macros.budget = Duration::ZERO;
    a.execute("@Long");
    assert!(a.macros.run.is_some());
    assert!(a.has_modal(), "nothing else can edit meanwhile");
    for _ in 0..10 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(a.macros.run.is_none(), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let step = a.editor.history.undo.last().unwrap();
    assert_eq!(step.records.0[0].sub.len(), 5);
    assert_eq!(a.history.log.records.back().unwrap().sub.len(), 5);
    a.execute("app.undo");
    assert!(a.editor.scene == before);

    a.execute("@Long");
    std::thread::sleep(macro_run::WINDOW_AFTER);
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![escape()]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.macros.run.is_none());
    assert_eq!(
        a.status,
        "Macro Long was stopped. Everything it did was undone"
    );
    assert!(a.editor.scene == before);
    assert!(!a.history.log.records.back().unwrap().ok);
}

#[test]
fn a_macro_cant_undo_what_came_before_it() {
    let mut a = app();
    a.execute("poly.flip");
    let before = a.editor.scene.clone();
    store(&a, "Undo", &["app.undo"]);
    a.execute("@Undo");
    assert!(a.editor.scene == before, "{}", a.status);
    store(
        &a,
        "Undo",
        &["poly.setPart A", "app.undo", "poly.setPart B"],
    );
    a.execute("@Undo");
    assert_eq!(a.status, "Macro Undo finished");
    a.execute("app.undo");
    assert!(a.editor.scene == before);
}

#[test]
fn the_recorder_keeps_lines_as_fired_and_undo_takes_them_out() {
    let mut a = app();
    a.execute("macro.record");
    a.execute("poly.flip");
    a.execute("Front View");
    a.execute("nosuch.command");
    a.execute("tool.set prim.cube ?");
    a.execute("poly.setPart Road");
    a.execute("cmds.batch c1:poly.flip c2:poly.flip");
    let all = [
        "poly.flip",
        "poly.setPart name:Road",
        "cmds.batch c1:poly.flip c2:poly.flip",
    ];
    assert_eq!(recorded(&a), all, "MAC-11");
    a.execute("app.undo");
    a.execute("app.undo");
    assert_eq!(recorded(&a), all[..1], "MAC-13");
    a.execute("app.redo");
    assert_eq!(recorded(&a), all[..2]);
    a.execute("macro.recordUICommands always");
    a.execute("Front View");
    a.execute("macro.record");
    a.execute("poly.flip");
    assert_eq!(recorded(&a).len(), 3, "{:?}", recorded(&a));
    assert_eq!(a.status, "Ready");
}

#[test]
fn a_replay_repeats_the_recording_as_one_step() {
    let mut a = app();
    a.execute("macro.replayRecorded");
    assert!(a.status.starts_with("Nothing is recorded"), "{}", a.status);
    a.execute("macro.record");
    a.execute("poly.flip");
    a.execute("macro.record");
    assert_eq!(a.status, "Recorded 1 line");
    let steps = a.editor.history.undo.len();
    let before = a.editor.scene.clone();
    a.execute("macro.replayRecorded count:3");
    assert_eq!(a.editor.history.undo.len(), steps + 1, "{}", a.status);
    assert_eq!(a.history.log.records.back().unwrap().sub.len(), 3);
    a.execute("app.undo");
    assert!(a.editor.scene == before);
}

#[test]
fn stored_macros_are_files_that_can_be_changed() {
    let mut a = app();
    a.execute("macro.record");
    a.execute("poly.setPart {100% \"done\"}");
    a.execute("poly.flip");
    a.execute("macro.record");
    a.execute("macro.storeRecorded name:{My Macro} desc:{Two lines}");
    assert_eq!(a.macros.stored.len(), 1, "{}", a.status);
    assert_eq!(a.macros.stored[0].file.description, "Two lines");
    let before = a.editor.scene.clone();
    a.execute("@{my macro}");
    assert_eq!(a.status, "Macro My Macro finished");
    assert!(a.editor.scene != before);
    // A taken name isn't replaced.
    a.execute("macro.storeRecorded name:{my macro}");
    assert!(a.status.contains("already"), "{}", a.status);
    a.execute("operandi.macro.setLine name:{My Macro} line:1 text:{poly.setPart Road}");
    a.execute("operandi.macro.setLine name:{My Macro} line:2");
    a.execute("operandi.macro.describe name:{My Macro} desc:{One line}");
    a.execute("operandi.macro.rename name:{My Macro} to:Roads");
    let stored = &a.macros.stored[0];
    assert_eq!(stored.name, "Roads", "{}", a.status);
    assert_eq!(stored.file.description, "One line");
    let lines: Vec<&str> = stored.file.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(lines, ["poly.setPart Road"]);
    a.execute("macro.run hash:Roads");
    assert_eq!(a.status, "Macro Roads finished");
    a.execute("operandi.macro.delete name:Roads");
    assert!(a.macros.stored.is_empty());
    a.execute("@Roads");
    assert_eq!(a.status, "No macro is called Roads");
}

#[test]
fn a_saved_file_runs_by_its_path() {
    let mut a = app();
    a.execute("macro.record");
    a.execute("poly.flip");
    a.execute("macro.record");
    let file = a.environment.paths().data_root().join("Some file.lxm");
    a.execute(&format!(
        "macro.saveRecorded filename:{{{}}}",
        file.display()
    ));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "#LXMacro#\npoly.flip\n"
    );
    let steps = a.editor.history.undo.len();
    a.execute(&format!("@{{{}}}", file.display()));
    a.execute(&format!("macro.runFile filename:{{{}}}", file.display()));
    assert_eq!(a.editor.history.undo.len(), steps + 2, "{}", a.status);
}

#[test]
fn macro_from_history_stores_the_selected_lines() {
    let mut a = app();
    a.execute("poly.flip");
    a.execute("poly.setPart Road");
    a.execute("macro.createFromHistory name:Roads");
    assert!(a.status.starts_with("Select lines"), "{}", a.status);
    let last = a.history.log.records.len() - 1;
    a.history.picked = [last - 2, last - 1].into();
    a.execute("macro.createFromHistory name:Roads");
    let lines = &a.macros.stored[0].file.lines;
    assert_eq!(lines[0].text, "poly.flip", "{}", a.status);
    assert_eq!(lines[1].text, "poly.setPart name:Road");
}

/// Drags in the active view from its centre.
fn drag(a: &mut Operandi, ctx: &Context, by: Vec2) {
    let from = a.viewport_rect.center();
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![press(from, true)]);
    for k in 1..=5 {
        let at = from + by * (k as f32 / 5.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(a, ctx, SIZE, vec![press(from + by, false)]);
    draw(a, ctx, SIZE, vec![]);
}

#[test]
fn replayed_drags_give_the_same_mesh() {
    for tool in ["TransformMove", "TransformRotate", "TransformScale"] {
        for drags in [1, 2] {
            let mut a = app();
            a.camera.view = View::Front;
            let ctx = window(&mut a);
            let start = a.editor.scene.clone();
            a.execute("macro.record");
            a.execute(&format!("tool.set {tool} on"));
            for n in 0..drags {
                drag(&mut a, &ctx, vec2(60. + 25. * n as f32, -40.));
            }
            a.execute("tool.drop");
            a.execute("macro.record");
            let dragged = points(&a);
            a.execute("app.undo");
            assert!(a.editor.scene == start, "{tool} {drags}");
            let lines = recorded(&a);
            a.execute("macro.replayRecorded");
            let off = points(&a)
                .iter()
                .zip(&dragged)
                .map(|(p, q)| (*p - *q).length())
                .fold(0., f64::max);
            assert!(
                off < 1e-6,
                "{tool} {drags}: off by {off}: {lines:#?} {}",
                a.status
            );
        }
    }
}

/// The tool bar and the keys turn tools on without a line of their own.
#[test]
fn a_tool_turned_on_by_a_button_is_recorded_and_a_canceled_one_isnt() {
    let mut a = app();
    a.camera.view = View::Front;
    let ctx = window(&mut a);
    a.execute("macro.record");
    a.run(Command::Activate(Tool::Move));
    draw(&mut a, &ctx, SIZE, vec![]);
    drag(&mut a, &ctx, vec2(60., -40.));
    a.run(Command::Drop);
    draw(&mut a, &ctx, SIZE, vec![]);
    let dragged = points(&a);
    a.run(Command::Activate(Tool::Bevel));
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::Cancel);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.execute("macro.record");
    let lines = recorded(&a);
    assert_eq!(lines[0], "tool.set TransformMove on", "{lines:#?}");
    assert_eq!(
        lines.last().unwrap(),
        "tool.set TransformMove off",
        "{lines:#?}"
    );
    a.execute("app.undo");
    a.execute("macro.replayRecorded");
    for (p, q) in points(&a).iter().zip(&dragged) {
        assert!((*p - *q).length() < 1e-6, "{lines:#?} {}", a.status);
    }
}

#[test]
fn settings_chosen_in_menus_are_recorded_as_their_lines() {
    let mut a = app();
    let ctx = window(&mut a);
    a.execute("macro.record");
    a.run(Command::ActionContext(ActionContext {
        center: CenterMode::Selection,
        axis: AxisOrientation::Selection,
    }));
    draw(&mut a, &ctx, SIZE, vec![]);
    a.execute("Symmetry x");
    a.execute("tool.set TransformRotate on");
    drag(&mut a, &ctx, vec2(60., 20.));
    a.execute("tool.drop");
    let dragged = points(&a);
    // A setting no line chooses again is named when recording stops.
    a.editor.symmetry.offset = 0.25;
    a.execute("macro.record");
    assert!(a.status.contains("Symmetry"), "{}", a.status);
    let lines = recorded(&a);
    assert_eq!(lines[0], "action center selection", "{lines:#?}");
    assert_eq!(lines[1], "Symmetry x", "{lines:#?}");
    a.execute("app.undo");
    a.run(Command::ActionContext(Default::default()));
    a.execute("Symmetry off");
    a.editor.symmetry.offset = 0.;
    a.execute("macro.replayRecorded");
    for (p, q) in points(&a).iter().zip(&dragged) {
        assert!((*p - *q).length() < 1e-6, "{lines:#?} {}", a.status);
    }
}

/// UIC-234: the button on a workbench runs the macro it kept.
#[test]
fn a_recorded_macro_becomes_a_workbench_button() {
    let mut a = app();
    a.execute("attr.formWorkbenchAddRecordedMacro asFile:false name:Flip");
    assert!(a.status.contains("Record"), "{}", a.status);
    a.execute("macro.record");
    a.execute("poly.flip");
    a.execute("macro.record");
    a.execute("attr.formWorkbenchAddRecordedMacro asFile:false name:{Flip it}");
    let line = "@{Flip it}";
    let form = a.forms.get(crate::workbench::TOOLBOX_WORKBENCH).unwrap();
    let button = form.controls.last().unwrap();
    assert_eq!(button.command.as_deref(), Some(line), "{}", a.status);
    assert!(a.line_state(line).is_none_or(|s| s.unavailable.is_none()));
    let steps = a.editor.history.undo.len();
    a.execute(line);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "{}", a.status);
}

#[test]
fn the_folded_strips_one_button_stops_the_recording() {
    let mut a = app();
    let ctx = window(&mut a);
    a.execute("macro.record");
    a.macros.panel.strip = false;
    let mut at = Pos2::ZERO;
    let mut show = |events| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let entry = ui.label("Command");
                let top = ui.next_widget_position();
                a.recorder_strip(ui, &entry);
                at = top + vec2(8., 8.);
            });
        });
        (at, a.macros.recorder.on)
    };
    let (at, on) = show(vec![]);
    assert!(on);
    let press = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    show(vec![Event::PointerMoved(at)]);
    show(vec![press(true)]);
    assert!(!show(vec![press(false)]).1);
    assert!(a.macros.panel.strip, "the strip shows, ready to replay");
}

#[test]
fn a_script_or_a_batch_cant_wait_inside_a_macro() {
    let mut a = app();
    store(&a, "Asks", &["poly.flip", "macro.storeRecorded"]);
    store(&a, "Batch", &["cmds.batch c1:@Asks"]);
    let before = a.editor.scene.clone();
    a.execute("macro.record");
    a.execute("poly.setPart Road");
    a.execute("macro.record");
    let before_run = a.editor.scene.clone();
    a.execute("@Batch");
    assert!(!a.history.log.records.back().unwrap().ok, "{}", a.status);
    assert!(a.editor.scene == before_run && before != before_run);
}

/// Undoing one drag inside the open tool takes its lines out again.
#[test]
fn undo_inside_a_tool_takes_only_that_drag_out() {
    let mut a = app();
    a.camera.view = View::Front;
    let ctx = window(&mut a);
    a.execute("macro.record");
    a.execute("tool.set TransformMove on");
    drag(&mut a, &ctx, vec2(60., -40.));
    let once = recorded(&a);
    drag(&mut a, &ctx, vec2(30., 0.));
    assert!(recorded(&a).len() > once.len());
    a.execute("app.undo");
    assert_eq!(recorded(&a), once);
    a.execute("tool.drop");
    let dragged = points(&a);
    a.execute("macro.record");
    a.execute("app.undo");
    a.execute("macro.replayRecorded");
    for (p, q) in points(&a).iter().zip(&dragged) {
        assert!((*p - *q).length() < 1e-6, "{once:#?} {}", a.status);
    }
}

#[test]
fn the_strip_and_the_scripts_tab_draw_and_run() {
    let mut a = app();
    let ctx = window(&mut a);
    store(&a, "Flip", &["poly.flip", "poly.setPart Road"]);
    a.history.open_height = 260.;
    a.history.tab = crate::command_history::Tab::Scripts;
    a.macros.panel.strip = true;
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert_eq!(a.macros.stored.len(), 1);
    a.execute("macro.record");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.macros.recorder.on);
}

/// MGP-20..26: picking by number.
#[test]
fn select_element_picks_by_number() {
    let mut a = app();
    let faces = |a: &Operandi| a.editor.scene.selection.faces.to_vec();
    a.execute("Vertices");
    a.execute("select.element 1 polygon set 2");
    assert_eq!(faces(&a), [2], "{}", a.status);
    assert_eq!(a.editor.scene.selection.mode, Mode::Vertex);
    a.execute("select.element layer:1 type:1 mode:1 index:0");
    assert_eq!(faces(&a), [2, 0], "{}", a.status);
    a.execute("select.element 1 vertex set 3");
    a.execute("select.element 1 polygon toggle 2");
    assert_eq!(faces(&a), [0]);
    let edge = a.editor.scene.active().unwrap().mesh.edges()[4];
    a.execute(&format!("select.element 1 edge set {} {}", edge.1, edge.0));
    assert_eq!(a.editor.scene.selection.edges.to_vec(), [edge]);
    a.execute("select.element 1 edge remove 4");
    assert!(a.editor.scene.selection.edges.is_empty());
    // Nothing there: no error and no undo step.
    let (before, steps) = (a.editor.scene.clone(), a.editor.history.undo.len());
    for line in [
        "0 polygon set 1",
        "9 polygon set 1",
        "-1 vertex set 0",
        "1 polygon set 99",
        "1 edge set 0 0",
    ] {
        a.execute(&format!("select.element {line}"));
        assert!(
            a.history.log.records.back().unwrap().ok,
            "{line}: {}",
            a.status
        );
    }
    assert!(a.editor.scene == before && a.editor.history.undo.len() == steps);
    for line in ["1 polygon", "1 face set 1", "1 polygon only 1"] {
        a.execute(&format!("select.element {line}"));
        assert!(!a.history.log.records.back().unwrap().ok, "{line}");
    }
    assert!(a.editor.scene == before);
    a.execute("app.undo");
    assert_eq!(a.editor.scene.selection.edges.to_vec(), [edge]);
}

/// MGP-81: the macro is a step of its own and the tool stays on, unless the
/// macro used one.
#[test]
fn a_tool_that_was_on_stays_on_around_a_macro() {
    let mut a = app();
    a.camera.view = View::Front;
    let ctx = window(&mut a);
    store(&a, "Flip", &["poly.flip"]);
    store(
        &a,
        "Move",
        &["tool.set TransformMove on", "tool.set TransformMove off"],
    );
    let start = points(&a);
    a.execute("tool.set TransformMove on");
    drag(&mut a, &ctx, vec2(60., -40.));
    let moved = points(&a);
    assert_ne!(start, moved);
    a.execute("@Flip");
    assert_eq!(a.status, "Macro Flip finished");
    let flipped = a.editor.scene.active().unwrap().mesh.clone();
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.history_tool().as_deref(), Some("TransformMove"));
    assert_eq!(a.status, "Macro Flip finished");
    assert!(a.editor.scene.active().unwrap().mesh == flipped);
    // A macro that isn't there leaves the tool on too.
    a.execute("@Nowhere");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.history_tool().is_some());
    // First goes the tool that came on again, as after any other tool.
    a.execute("app.undo");
    assert_eq!(a.history_tool(), None);
    a.execute("app.undo");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(points(&a) == moved && a.editor.scene.active().unwrap().mesh != flipped);
    a.execute("app.undo");
    assert_eq!(points(&a), start);
    a.execute("tool.set TransformMove on");
    a.execute("@Move");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.history_tool(), None);
}

/// MGP-51, MGP-55: true starts, false stops, replaying ends the recording,
/// and a tool still on gets its last line.
#[test]
fn recording_starts_and_stops_by_state() {
    let mut a = app();
    a.execute("macro.record false");
    assert!(!a.macros.recorder.on);
    a.execute("macro.record true");
    a.execute("poly.flip");
    a.execute("macro.record state:true");
    assert_eq!(recorded(&a), ["poly.flip"], "goes on");
    a.execute("macro.record ?");
    assert_eq!(a.status, "1");
    a.execute("macro.replayRecorded");
    assert!(!a.macros.recorder.on);
    assert_eq!(a.status, "Macro Recorded finished");
    a.execute("macro.record true");
    a.execute("tool.set TransformMove on");
    a.execute("macro.record false");
    let lines = recorded(&a);
    assert_eq!(lines.first().unwrap(), "tool.set TransformMove on");
    assert_eq!(lines.last().unwrap(), "tool.set TransformMove off");
    assert!(a.history_tool().is_some(), "the tool itself stays on");
    a.execute("macro.recordUICommands auto");
    assert_eq!(a.macros.recorder.ui_lines.id(), "automatic");
    a.execute("macro.recordUICommands 2");
    assert_eq!(a.macros.recorder.ui_lines.id(), "never");
}

/// MGP-70, MGP-74.
#[test]
fn arguments_must_fit_and_keep_their_spaces() {
    let mut a = app();
    store(&a, "Part", &["poly.setPart %1"]);
    store(&a, "Outer", &["@Part %1"]);
    let before = a.editor.scene.clone();
    a.execute("@Part a b");
    assert_eq!(a.status, "The macro Part takes 1 at most, 2 given");
    a.execute("@Part");
    assert!(
        a.status.contains("argument %1 wasn't given"),
        "{}",
        a.status
    );
    assert!(a.editor.scene == before);
    a.execute("@Outer {My Road}");
    let step = a.editor.history.undo.last().unwrap();
    assert!(
        step.records.0[0].sub.iter().any(|s| s.contains("My Road")),
        "{} {:?}",
        a.status,
        step.records.0
    );
}

/// MGP-86.
#[test]
fn stored_macros_are_copied_saved_and_added_to() {
    let mut a = app();
    store(&a, "Flip", &["# mine", "poly.flip"]);
    a.execute("operandi.macro.duplicate name:Flip");
    let names =
        |a: &Operandi| -> Vec<String> { a.macros.stored.iter().map(|m| m.name.clone()).collect() };
    assert_eq!(names(&a), ["Flip", "Flip 2"], "{}", a.status);
    a.execute("operandi.macro.duplicate name:Flip to:{flip 2}");
    assert!(a.status.contains("already"), "{}", a.status);
    a.execute("operandi.macro.addFromHistory name:Flip");
    assert!(a.status.contains("Select lines"), "{}", a.status);
    a.execute("poly.setPart {5%1 off}");
    let last = a.history.log.records.len() - 1;
    a.history.picked.insert(last);
    a.execute("operandi.macro.addFromHistory name:Flip");
    let lines = |a: &Operandi| a.macros.stored[0].file.lines.clone();
    assert_eq!(lines(&a).len(), 2, "{}", a.status);
    assert_eq!(lines(&a)[1].text, "poly.setPart name:\"5%%1 off\"");
    let file = a.environment.paths().macros().join("sub/Copy.lxm");
    a.execute(&format!(
        "operandi.macro.save name:Flip filename:{{{}}}",
        file.display()
    ));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("# mine\npoly.flip\n"), "{text}");
}
