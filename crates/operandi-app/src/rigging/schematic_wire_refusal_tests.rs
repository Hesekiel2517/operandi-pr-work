//! NG-34, NG-185: over a port that can't take it the wire turns red and
//! the reason shows by the pointer; let go there, nothing changes and the
//! reason stays. A step whose commands are refused changes nothing either.
use super::schematic_canvas_tests::{FIRST_STEP, Rig, button};
use super::schematic_channel_pick::{pick_lines, pick_rows};
use super::schematic_replace_wire::check;
use super::schematic_ui::connect_line;
use crate::node_canvas::model::{PortRef, Side};
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, Shape};
use operandi_core::rigging::graph_ports;
use operandi_core::schematic_layout::ADD;
use operandi_core::schematic_pages::PageId;

/// The rig, with the first item's Position X, which Math reads, also shown
/// as an input.
fn with_input() -> Rig {
    let mut rig = Rig::new();
    let line = format!(
        "operandi.graph.map node:{} channel:pos.X as:input",
        rig.item(0)
    );
    rig.s.a.execute(&line);
    rig.frame(vec![]);
    rig
}

/// Presses on `from` and moves to `to`; the button stays down.
fn hold(rig: &mut Rig, from: Pos2, to: Pos2) -> Vec<Shape> {
    let first = from + (to - from).normalized() * FIRST_STEP;
    rig.frame(vec![Event::PointerMoved(from)]);
    rig.frame(vec![button(
        from,
        PointerButton::Primary,
        true,
        Modifiers::NONE,
    )]);
    rig.frame(vec![Event::PointerMoved(first)]);
    rig.frame(vec![Event::PointerMoved(to)]);
    rig.frame(vec![]).0
}

fn let_go(rig: &mut Rig, at: Pos2) -> Vec<String> {
    let up = button(at, PointerButton::Primary, false, Modifiers::NONE);
    let mut lines = rig.frame(vec![up]).1;
    lines.extend(rig.frame(vec![]).1);
    lines
}

fn red(shapes: &[Shape]) -> bool {
    // The rig draws a wire's loose end straight.
    let error = crate::theme::error();
    let red = |s: &Shape| matches!(s, Shape::LineSegment { stroke, .. } if stroke.color == error);
    shapes.iter().any(red)
}

fn says(shapes: &[Shape], words: &str) -> bool {
    let has = |s: &Shape| matches!(s, Shape::Text(t) if t.galley.text().contains(words));
    shapes.iter().any(has)
}

const LOOP: &str = "This would make a loop through";

#[test]
fn ng185_a_wire_that_would_loop_is_red_with_the_reason_and_changes_nothing() {
    let mut rig = with_input();
    let (math, item) = (rig.piece_key(), rig.item(0));
    let (from, to) = (
        rig.port(&math, "out", true),
        rig.port(&item, "pos.X", false),
    );
    let undo = rig.s.a.editor.history.undo.len();
    let shapes = hold(&mut rig, from, to);
    assert!(red(&shapes), "the wire is red");
    assert!(says(&shapes, LOOP), "the reason is by the pointer");
    let lines = let_go(&mut rig, to);
    assert!(lines.is_empty(), "{lines:?}");
    assert!(rig.s.a.status.starts_with(LOOP), "{}", rig.s.a.status);
    assert!(rig.s.a.status.contains("Math"), "{}", rig.s.a.status);
    assert_eq!(rig.s.a.editor.history.undo.len(), undo);
    // The reason stays by the pointer until it leaves.
    let shapes = rig.frame(vec![]).0;
    assert!(says(&shapes, LOOP) && !red(&shapes));
    rig.frame(vec![Event::PointerMoved(to + eframe::egui::vec2(60., 0.))]);
    assert_eq!(rig.s.a.schematic.canvas.refusal(), None);
}

#[test]
fn ng34_a_wire_that_fits_is_not_red() {
    let mut rig = with_input();
    let (math, item) = (rig.piece_key(), rig.item(0));
    let (from, to) = (rig.port(&item, "pos.X", true), rig.port(&math, "B", false));
    let shapes = hold(&mut rig, from, to);
    assert!(!red(&shapes));
    let lines = let_go(&mut rig, to);
    assert_eq!(lines.len(), 1, "{lines:?} {}", rig.s.a.status);
}

/// A nodegraph port from Math's output.
fn math_port(rig: &mut Rig) -> u64 {
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let math = rig.piece_key();
    rig.s.a.execute(&format!(
        "operandi.graph.ngPortAdd workspace:{ws} node:{math} channel:{{out}} at:300/300"
    ));
    let ports = graph_ports::ports(&rig.s.a.editor.scene);
    ports.first().expect("a port").id
}

#[test]
fn ng34_a_refused_nodegraph_port_connection_adds_nothing() {
    let mut rig = with_input();
    let port = math_port(&mut rig);
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let page = PageId::Saved(ws);
    let view = rig.s.a.schematic_page(page);
    let to = PortRef::new(rig.item(0), "pos.X", Side::Input);
    let rig_before = rig.s.a.editor.scene.animation.rig.clone();
    let undo = rig.s.a.editor.history.undo.len();
    let a = &mut rig.s.a;
    let lines = a.schematic_port_feed_lines(page, &view, port, None, &to, [0., 0.]);
    assert!(lines.len() > 2, "the wire and the port: {lines:?}");
    a.schematic_run(lines);
    assert_eq!(a.editor.scene.animation.rig, rig_before);
    assert_eq!(a.editor.history.undo.len(), undo);
    assert!(a.status.contains("depend on itself"), "{}", a.status);
}

#[test]
fn ng34_a_refused_replacement_keeps_the_old_wire() {
    let mut rig = Rig::new();
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let view = rig.s.a.schematic_page(PageId::Saved(ws));
    let (item, math) = (rig.item(2), rig.piece_key());
    let (from, to) = ((item.as_str(), "rot.Y"), (math.as_str(), "A"));
    let line = connect_line(&view.schematic, from.0, from.1, to.0, to.1).unwrap();
    let Some(Err(ask)) = check(&view.schematic, from, to, line) else {
        panic!("A has a wire");
    };
    let before = rig.s.a.editor.scene.animation.rig.clone();
    let undo = rig.s.a.editor.history.undo.len();
    rig.s.a.schematic_run(ask.lines);
    assert_eq!(rig.s.a.editor.scene.animation.rig, before);
    assert_eq!(rig.s.a.editor.history.undo.len(), undo);
}

/// The refusal of row `name` in the open "+" menu.
fn row(rig: &Rig, name: &str) -> Option<String> {
    let pick = rig.s.a.schematic.pick.as_ref().expect("the menu is open");
    let rows = pick_rows(&rig.s.a.editor.scene, pick);
    let row = rows.into_iter().find(|r| r.name == name);
    row.unwrap_or_else(|| panic!("no {name} row")).refused
}

/// Sylvain's QA, 2026-12-31: the list offered the channel Math reads, and
/// refused it once picked.
#[test]
fn ng178_the_menu_greys_the_channels_that_would_loop() {
    let mut rig = Rig::new();
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let view = rig.s.a.schematic_page(PageId::Saved(ws));
    let (item, math) = (rig.item(0), rig.piece_key());
    let mut lines = vec![];
    let a = &mut rig.s.a;
    a.schematic_drop(&view.schematic, &math, "out", &item, ADD, None, &mut lines);
    assert!(lines.is_empty(), "{lines:?}");
    let why = row(&rig, "pos.X").expect("Math reads it");
    assert!(why.starts_with(LOOP), "{why}");
    assert_eq!(row(&rig, "pos.Y"), None);
}

#[test]
fn ng178_a_nodegraph_ports_wire_on_plus_picks_the_input_it_feeds() {
    let mut rig = Rig::new();
    let port = math_port(&mut rig);
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let page = PageId::Saved(ws);
    let view = rig.s.a.schematic_page(page);
    let first = PortRef::new(rig.item(2), "pos.Y", Side::Input);
    let a = &mut rig.s.a;
    let lines = a.schematic_port_feed_lines(page, &view, port, None, &first, [0., 0.]);
    a.schematic_run(lines);
    let ports = graph_ports::ports(&a.editor.scene);
    let gives = ports[0].instances.iter().position(|i| !i.receiving);
    let from = graph_ports::instance_key(port, gives.unwrap_or_else(|| panic!("{}", a.status)));
    let view = rig.s.a.schematic_page(page);
    let from = PortRef::new(from, "out", Side::Output);
    let to = PortRef::new(rig.item(0), ADD, Side::Input);
    let mut lines = vec![];
    let a = &mut rig.s.a;
    assert!(a.schematic_port_dropped(page, &view, &from, &to, None, &mut lines));
    assert!(lines.is_empty(), "{lines:?}");
    assert!(row(&rig, "pos.X").is_some_and(|w| w.starts_with(LOOP)));
    assert_eq!(row(&rig, "pos.Z"), None);
    let pick = rig.s.a.schematic.pick.take().unwrap();
    let undo = rig.s.a.editor.history.undo.len();
    rig.s.a.schematic_run(pick_lines(&pick, "pos.Z"));
    let a = &rig.s.a;
    let fed = format!("{}|pos.Z", to.node.0);
    let ports = graph_ports::ports(&a.editor.scene);
    let mut instances = ports[0].instances.iter();
    assert!(instances.any(|i| i.feeds.contains(&fed)), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), undo + 1, "one undo step");
}
