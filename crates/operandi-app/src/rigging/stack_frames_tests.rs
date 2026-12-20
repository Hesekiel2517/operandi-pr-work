//! Node graph 4.9: a Mesh Stack unfolded on a rig page (NG-465), through
//! real egui input on the rig canvas.
use super::schematic_canvas_tests::{FIRST_STEP, Rig, button, key};
use super::stack_frames::{accepts, frame_key, key_in};
use crate::node_canvas::events::WireDrop;
use crate::node_canvas::model::{PortRef, Side};
use eframe::egui::epaint::Shape;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use operandi_core::Command;
use operandi_core::rigging::schematic_unfold;

const LEFT: PointerButton = PointerButton::Primary;

/// The rig scene with a Mesh Stack on its first item; that item's id.
fn rig() -> (Rig, u64) {
    let mut rig = Rig::new();
    let id = rig.s.ids[0];
    let a = &mut rig.s.a;
    a.execute(&format!("select.item item:{id}"));
    a.editor
        .dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    rig.frame(vec![]);
    (rig, id)
}

fn ws(rig: &Rig) -> u64 {
    rig.s.a.editor.scene.animation.rig.workspaces[0].id
}

fn unfold(rig: &mut Rig, id: u64) {
    let ws = ws(rig);
    rig.s.a.execute(&format!(
        "operandi.graph.unfold workspace:{ws} nodes:item:{id} on:true"
    ));
    rig.frame(vec![]);
    rig.frame(vec![]);
}

/// The centre of every text shape reading `text`, on screen.
fn texts(rig: &mut Rig, text: &str) -> Vec<Pos2> {
    let (shapes, _) = rig.frame(vec![]);
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
            _ => None,
        })
        .collect()
}

fn text(rig: &mut Rig, t: &str) -> Pos2 {
    *texts(rig, t)
        .first()
        .unwrap_or_else(|| panic!("no \"{t}\" on the canvas"))
}

fn click(rig: &mut Rig, p: Pos2) -> Vec<String> {
    let mut lines = vec![];
    for events in [
        vec![Event::PointerMoved(p)],
        vec![button(p, LEFT, true, Modifiers::NONE)],
        vec![button(p, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    lines
}

fn drag(rig: &mut Rig, from: Pos2, to: Pos2) -> Vec<String> {
    let first = from + (to - from).normalized() * FIRST_STEP;
    let mut lines = vec![];
    for events in [
        vec![Event::PointerMoved(from)],
        vec![button(from, LEFT, true, Modifiers::NONE)],
        vec![Event::PointerMoved(first)],
        vec![Event::PointerMoved(to)],
        vec![button(to, LEFT, false, Modifiers::NONE)],
        vec![],
    ] {
        lines.extend(rig.frame(events).1);
    }
    lines
}

fn unfolded(rig: &Rig) -> bool {
    !schematic_unfold::unfolded(&rig.s.a.editor.scene, ws(rig)).is_empty()
}

fn stack_title(rig: &Rig, id: u64) -> String {
    format!("{} Stack", rig.s.a.editor.scene.item(id).unwrap().name)
}

#[test]
fn ng465_the_mark_unfolds_a_stack_under_its_node_and_folds_it_back() {
    let (mut rig, id) = rig();
    let title = stack_title(&rig, id);
    assert!(texts(&mut rig, &title).is_empty());
    let mark = text(&mut rig, "▸");
    let lines = click(&mut rig, mark);
    assert_eq!(
        lines,
        [format!(
            "operandi.graph.unfold workspace:{} nodes:item:{id}",
            ws(&rig)
        )]
    );
    assert!(unfolded(&rig));
    rig.frame(vec![]);
    let title = text(&mut rig, &title);
    let node = rig.node_screen(&format!("item:{id}")).unwrap();
    assert!(title.y > node.y, "the frame hangs under its node");
    for step in ["Base Mesh", "Result"] {
        assert_eq!(texts(&mut rig, step).len(), 1, "{step} in the frame");
    }
    // ▾ on the frame folds it, one undo step each way.
    let marks = texts(&mut rig, "▾");
    assert_eq!(marks.len(), 2, "on the node and on the frame");
    let lowest = marks
        .into_iter()
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    click(&mut rig, lowest);
    assert!(!unfolded(&rig));
    rig.s.a.execute("app.undo");
    assert!(unfolded(&rig));
}

#[test]
fn ng465_a_click_in_the_frame_edits_that_stack_and_one_outside_lets_it_go() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let base = text(&mut rig, "Base Mesh");
    let lines = click(&mut rig, base);
    assert_eq!(lines, [format!("select.item item:op:{id}:base")]);
    assert_eq!(rig.s.a.schematic.frame.item, Some(id));
    assert!(rig.s.a.schematic.frame.selected.contains("base"));
    let path = rig.s.a.schematic_path();
    assert!(
        path.0.last().unwrap().label.ends_with("Stack (unfolded)"),
        "the breadcrumb names the stack being edited"
    );
    // The panel's own stack level keeps its state.
    assert_eq!(rig.s.a.schematic.stack.item, None);
    let canvas = rig.canvas();
    click(&mut rig, canvas.right_bottom() - vec2(20., 20.));
    assert_eq!(rig.s.a.schematic.frame.item, None);
}

#[test]
fn ng465_moving_a_box_in_the_frame_saves_its_place_on_the_stack() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let base = text(&mut rig, "Base Mesh");
    let lines = drag(&mut rig, base, base + vec2(0., 60.));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].starts_with(&format!("operandi.graph.place level:stack:{id} nodes:base")),
        "{lines:?}"
    );
    let layout = &rig
        .s
        .a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .layout;
    assert!(layout.contains_key("base"));
    // The rig page didn't move.
    assert!(
        rig.s
            .a
            .history
            .log
            .records
            .iter()
            .all(|r| !r.line.contains("schematicPlace"))
    );
}

#[test]
fn ng465_delete_in_the_frame_deletes_the_stack_step() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let op = rig
        .s
        .a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[0]
        .id;
    let step = rig.s.a.schematic.frames[0]
        .graph
        .nodes
        .iter()
        .find(|n| n.role == "step")
        .unwrap()
        .label
        .clone();
    // Steps are numbered in chain order (NG-460).
    let at = text(&mut rig, &format!("1 · {step}"));
    click(&mut rig, at);
    assert!(
        rig.s
            .a
            .schematic
            .frame
            .selected
            .contains(&format!("op:{op}"))
    );
    let p = at;
    let mut lines = vec![];
    for events in [vec![Event::PointerMoved(p)], vec![key(Key::Delete)], vec![]] {
        lines.extend(rig.frame(events).1);
    }
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with(&format!("operandi.graph.delete level:stack:{id}"))),
        "{lines:?}"
    );
    assert!(
        rig.s
            .a
            .editor
            .scene
            .item(id)
            .unwrap()
            .mesh_stack
            .as_ref()
            .is_none_or(|s| s.ops.is_empty())
    );
}

#[test]
fn ng465_a_wire_between_a_frame_and_the_rig_is_refused() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let frames = rig.s.a.schematic.frames.clone();
    let inner = PortRef::new(key_in(id, "base"), "mesh", Side::Output);
    let on_rig = PortRef::new(rig.item(2), "pos.X", Side::Input);
    assert!(!accepts(&frames, &inner, &on_rig));
    assert!(accepts(
        &frames,
        &on_rig,
        &PortRef::new(rig.item(1), "pos.X", Side::Input)
    ));
    let before = rig.s.a.history.log.records.len();
    let handled = rig
        .s
        .a
        .stack_frames_wire(&inner, None, &WireDrop::Incompatible { to: on_rig });
    assert!(handled);
    assert!(
        rig.s.a.status.contains("stay in its frame"),
        "{}",
        rig.s.a.status
    );
    assert_eq!(rig.s.a.history.log.records.len(), before);
    assert!(frames.iter().any(|f| f.item == id));
    let _ = frame_key(id);
}
