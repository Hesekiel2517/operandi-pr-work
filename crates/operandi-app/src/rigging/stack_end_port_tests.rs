//! The end of a Mesh Stack on the Schematic (`stack_end_port.rs`,
//! NG-467a): the wire into the stack's `mesh` output, in its tab and in
//! its frame on a rig page, and what the end turns off.
use super::stack_canvas_tests::{event, ops, port, stacked};
use super::stack_columns::{COLUMNS, Columns};
use super::stack_end_port::off_nodes;
use super::stack_frames::MESH_OUT;
use super::stack_frames_tests::{click, drag, rig, text, texts, unfold};
use super::stack_ports::RigView;
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::model::{CanvasModel, PortRef, Side};
use crate::node_canvas::view::Transform;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use operandi_core::Command;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::stack_level::{self, StackGraph, end_node};
use std::collections::BTreeSet;

const PANEL: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(900., 600.),
};

fn graph(app: &crate::Operandi, id: u64) -> StackGraph {
    stack_level::build(&app.editor, id).unwrap()
}

/// The tab's columns, as shown in `PANEL`; kept on the level.
fn show_columns(app: &mut crate::Operandi, id: u64) -> Columns {
    let mut c = Columns::new(&app.editor.scene, &RigView::new(), &graph(app, id));
    c.placed(PANEL, 1.);
    app.schematic.stack.item = Some(id);
    app.schematic.stack.columns = Some(c.clone());
    c
}

fn model(app: &mut crate::Operandi, id: u64) -> CanvasModel {
    let (g, columns) = (graph(app, id), show_columns(app, id));
    let out = std::cell::RefCell::new(None);
    eframe::egui::__run_test_ui(|ui| {
        let none = Default::default();
        let mut m = super::stack_canvas::stack_model(ui, &g, &none, None, None, &[]);
        columns.draw(&g, &[], &mut m);
        out.replace(Some(m));
    });
    out.into_inner().unwrap()
}

fn key(op: u64) -> String {
    format!("op:{op}")
}

fn output() -> PortRef {
    PortRef::new(COLUMNS, MESH_OUT, Side::Input)
}

/// Lets a wire from `from` go on `to` in the tab.
fn wire(app: &mut crate::Operandi, id: u64, from: PortRef, lifted: Option<PortRef>, to: PortRef) {
    show_columns(app, id);
    let drop = WireDrop::Compatible { to };
    event(app, id, CanvasEvent::WireDropped { from, lifted, drop });
}

#[test]
fn ng467a_a_wire_to_the_output_ends_the_stack_and_keeps_the_order() {
    let (mut app, id, ops0) = stacked(3);
    let undo = app.editor.history.undo.len();
    wire(
        &mut app,
        id,
        port(&key(ops0[0]), Side::Output),
        None,
        output(),
    );
    assert_eq!(end_node(&graph(&app, id)), key(ops0[0]), "{}", app.status);
    assert_eq!(ops(&app, id), ops0);
    assert_eq!(app.editor.history.undo.len(), undo + 1);
    // From the port to a step, the other way round.
    wire(
        &mut app,
        id,
        output(),
        None,
        port(&key(ops0[1]), Side::Output),
    );
    assert_eq!(end_node(&graph(&app, id)), key(ops0[1]), "{}", app.status);
    // A wire taken off the next step and let go there: the same.
    wire(
        &mut app,
        id,
        port("base", Side::Output),
        Some(port(&key(ops0[0]), Side::Input)),
        output(),
    );
    assert_eq!(end_node(&graph(&app, id)), "base", "{}", app.status);
    wire(
        &mut app,
        id,
        port(&key(ops0[2]), Side::Output),
        None,
        output(),
    );
    let g = graph(&app, id);
    assert_eq!(end_node(&g), key(ops0[2]));
    assert!(g.nodes.iter().all(|n| !n.past_end && !n.unplugged));
    // What the canvas lights up while dragging.
    let c = show_columns(&mut app, id);
    assert!(c.accepts(&g, &port(&key(ops0[0]), Side::Output), &output()));
    assert!(c.accepts(&g, &output(), &port("base", Side::Output)));
    assert!(!c.accepts(&g, &port(&key(ops0[0]), Side::Input), &output()));
}

#[test]
fn ng467a_the_nodes_the_end_turns_off_are_dimmed_and_stay_wired() {
    let (mut app, id, ops) = stacked(2);
    app.editor
        .dispatch(Command::MeshOpCreate("poly.extrude.item".into()))
        .unwrap();
    let last = super::stack_canvas_tests::ops(&app, id)[2];
    let (_, kind) = SelKind::menu().into_iter().next().unwrap();
    app.editor
        .dispatch(Command::MeshOpSelOp {
            op: OpRef { item: id, op: last },
            edit: SelOpEdit::Add(SelOp::new(kind)),
        })
        .unwrap();
    assert!(off_nodes(&graph(&app, id)).is_empty());
    let before = model(&mut app, id);
    app.execute(&stack_level::end_line(id, &key(ops[0])));
    let g = graph(&app, id);
    let off = off_nodes(&g);
    let sel = g.nodes.iter().find(|n| n.role == "selection").unwrap();
    let (b, c) = (key(ops[1]), key(last));
    let expected = BTreeSet::from([b.as_str(), c.as_str(), sel.key.as_str()]);
    assert_eq!(off, expected);
    let after = model(&mut app, id);
    let badge_off = |m: &CanvasModel, k: &str| {
        let b = m.boxes.iter().find(|b| b.id.0 == k).unwrap();
        (b.look.badge_off, b.look.text)
    };
    assert_eq!(
        badge_off(&after, &key(ops[0])),
        badge_off(&before, &key(ops[0]))
    );
    assert!(badge_off(&after, &b).0);
    assert_ne!(badge_off(&after, &b).1, badge_off(&before, &b).1);
    // The wires between them stay, dimmed; no node moved.
    let into = |m: &CanvasModel, k: &str| {
        let w = m
            .wires
            .iter()
            .find(|w| w.to.node.0 == k && w.to.port == "mesh");
        w.map(|w| (w.from.clone(), w.colour)).unwrap()
    };
    assert_eq!(into(&after, &c).0, into(&before, &c).0);
    assert_ne!(into(&after, &c).1, into(&before, &c).1);
    for (a, b) in after.boxes.iter().zip(&before.boxes) {
        assert_eq!((&a.id, a.rect[0], a.rect[1]), (&b.id, b.rect[0], b.rect[1]));
    }
}

#[test]
fn ng467a_a_step_added_into_the_last_wire_becomes_the_end() {
    let (mut app, id, ops0) = stacked(2);
    let add = |app: &mut crate::Operandi| {
        let g = graph(app, id);
        let last = g.wires.iter().find(|w| w.to == "result").unwrap();
        let to = super::stack_add::AddTo::Into(super::stack_add::wire_id(last));
        let at = super::stack_canvas::places(&g);
        let level = stack_level::address(id);
        let line = super::stack_add::add_line(&g, &at, &level, "prim.cube.item", &to).unwrap();
        app.stack_run(vec![line.clone()]);
        line
    };
    // Nothing comes after: nothing moves.
    let line = add(&mut app);
    assert!(!line.contains("place:"), "{line}");
    let top = ops(&app, id)[2];
    assert_eq!(end_node(&graph(&app, id)), key(top), "{}", app.status);
    // Before the steps that are off, which make room and stay off.
    app.execute(&stack_level::end_line(id, &key(ops0[0])));
    let line = add(&mut app);
    assert!(line.contains(&format!("place:{{op:{}@", ops0[1])), "{line}");
    assert!(!line.contains("result@"), "{line}");
    let now = ops(&app, id);
    assert_eq!((now[0], now[2], now[3]), (ops0[0], ops0[1], top));
    let g = graph(&app, id);
    assert_eq!(end_node(&g), key(now[1]));
    assert!(g.node(&key(top)).unwrap().past_end);
}

#[test]
fn ng467a_the_view_moves_a_new_last_step_clear_of_the_column() {
    let (mut app, id, _) = stacked(4);
    let t = |app: &crate::Operandi| Transform {
        origin: Vec2::ZERO,
        pan: app.schematic.stack.shell.view.pan,
        zoom: 1.,
    };
    let limit = show_columns(&mut app, id).outputs_left();
    let was = graph(&app, id);
    app.execute(&format!(
        "operandi.graph.add level:stack:{id} kind:prim.cube.item"
    ));
    app.stack_show_new_end(&was, t(&app));
    let g = graph(&app, id);
    let i = (g.nodes.iter().position(|n| n.key == end_node(&g))).unwrap();
    let right = |app: &crate::Operandi| {
        let at = super::stack_canvas::places(&g)[i];
        let w = super::stack_canvas::box_size(&g.nodes[i])[0];
        t(app).to_screen(at + vec2(w, 0.)).x
    };
    assert!(right(&app) < limit, "{} {limit}", right(&app));
    // Shown already: the view stays.
    let pan = app.schematic.stack.shell.view.pan;
    assert!(pan.x < 0.);
    app.stack_show_new_end(&was, t(&app));
    assert_eq!(app.schematic.stack.shell.view.pan, pan);
}

#[test]
fn ng288_freeze_all_is_the_base_meshs_and_bakes_what_runs() {
    let (mut app, id, ops0) = stacked(3);
    let line = super::stack_menu::freeze_all(&graph(&app, id)).unwrap();
    assert!(line.ends_with(&format!(":{}", ops0[2])), "{line}");
    app.execute(&stack_level::end_line(id, &key(ops0[1])));
    let line = super::stack_menu::freeze_all(&graph(&app, id)).unwrap();
    app.stack_run(vec![line]);
    assert_eq!(ops(&app, id), ops0[2..], "{}", app.status);
    let g = graph(&app, id);
    assert_eq!(end_node(&g), "base", "the step that was off stays off");
    assert_eq!(super::stack_menu::freeze_all(&g), None);
}

#[test]
fn ng288_a_steps_menu_turns_it_off_and_on_with_the_selected_ones() {
    let (mut app, id, ops) = stacked(3);
    let on = |app: &crate::Operandi| -> Vec<bool> {
        let g = graph(app, id);
        let steps = ops.iter().map(|op| g.node(&key(*op)).unwrap().enabled);
        steps.collect()
    };
    let pick = |app: &mut crate::Operandi, selected: &[u64], op: u64| {
        let g = graph(app, id);
        let selected = selected.iter().map(|op| key(*op)).collect();
        let n = g.node(&key(op)).unwrap();
        let lines = super::stack_menu::enable_lines(&g, &selected, n);
        app.stack_run(lines);
    };
    // One that isn't selected goes alone.
    pick(&mut app, &[ops[0], ops[1]], ops[2]);
    assert_eq!(on(&app), [true, true, false], "{}", app.status);
    pick(&mut app, &[], ops[2]);
    assert_eq!(on(&app), [true; 3]);
    // A selected one takes the others along, one undo step.
    let undo = app.editor.history.undo.len();
    pick(&mut app, &[ops[0], ops[1]], ops[1]);
    assert_eq!(on(&app), [false, false, true]);
    assert_eq!(app.editor.history.undo.len(), undo + 1);
    app.run(Command::Undo);
    assert_eq!(on(&app), [true; 3]);
}

#[test]
fn ng467a_a_wire_drawn_in_a_frame_to_its_output_ends_the_stack() {
    let (mut rig, id) = rig();
    // By its mark, so the nodes beside it make room for the frame.
    let mark = text(&mut rig, "1 step");
    click(&mut rig, mark);
    rig.frame(vec![]);
    let f = rig.s.a.schematic.frames[0].clone();
    let t = rig.s.a.schematic.transform.unwrap();
    assert!(f.inner.iter().all(|(k, _)| k != "result"));
    let base = f.inner.iter().find(|(k, _)| k == "base").unwrap().1;
    // Base Mesh's one row: its mesh output, on its right edge.
    let row = super::stack_canvas::HEADER_H + (base.height() - super::stack_canvas::HEADER_H) / 2.;
    let from = t.to_screen(pos2(base.right(), base.top() + row));
    // The frame's `mesh` output: beside its name in the right bank, its
    // inner dot on the bank's inner edge.
    let (banks, _) = super::stack_frames::frame_banks_for(&f.names, false);
    let bank = t.to_screen(f.rect.right_center()).x - banks.depth[1] * t.zoom;
    let names = texts(&mut rig, "mesh");
    let name = names.iter().find(|p| p.x > bank).expect("the bank's name");
    let to = pos2(bank, name.y);
    let undo = rig.s.a.editor.history.undo.len();
    drag(&mut rig, from, to);
    assert_eq!(end_node(&graph(&rig.s.a, id)), "base", "{}", rig.s.a.status);
    assert_eq!(rig.s.a.editor.history.undo.len(), undo + 1);
    assert!(graph(&rig.s.a, id).node("op:1").unwrap().past_end);
}

#[test]
fn ng467a_a_frames_output_takes_only_its_own_stacks_mesh() {
    let (mut rig, id) = rig();
    unfold(&mut rig, id);
    let frames = rig.s.a.schematic.frames.clone();
    let inside = PortRef::new(format!("item:{id}"), MESH_OUT, Side::Input);
    let inner = |k: &str, side| port(&super::stack_frames::key_in(id, k), side);
    let accepts =
        |a: &PortRef, b: &PortRef| super::stack_frame_events::accepts(&frames, None, a, b);
    assert!(accepts(&inner("base", Side::Output), &inside));
    assert!(accepts(&inside, &inner("op:1", Side::Output)));
    assert!(!accepts(&inner("op:1", Side::Input), &inside));
    let other = rig.s.ids[2];
    let rig_port = PortRef::new(format!("item:{other}"), MESH_OUT, Side::Output);
    assert!(!accepts(&rig_port, &inside));
}

#[test]
fn ng467a_a_later_steps_eye_and_menu_turn_it_on_again() {
    use crate::items::mesh_stack_ui::OpKey;
    use crate::tree_list::{Cell, TreeEvent};
    let (mut app, id, ops) = stacked(4);
    let end = |app: &mut crate::Operandi| app.execute(&stack_level::end_line(id, &key(ops[1])));
    let eyes = |app: &crate::Operandi| -> Vec<bool> {
        let item = app.editor.scene.item(id).unwrap().clone();
        let rows = app.mesh_stack_rows(&item, None, false);
        let eye = |op: &u64| {
            let row = rows.iter().find(|r| r.key == OpKey::Op(id, *op)).unwrap();
            matches!(row.cells[0], Cell::Toggle { on: true, .. })
        };
        ops.iter().map(eye).collect()
    };
    end(&mut app);
    assert_eq!(eyes(&app), [true, true, false, false]);
    // One click on its eye: the step runs, with the ones before it.
    let ctx = eframe::egui::Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            let list = app.editor.scene.item(id).unwrap().mesh_stack.clone();
            let toggle = TreeEvent::Toggle {
                key: OpKey::Op(id, ops[3]),
                column: 0,
                solo: false,
                add: false,
            };
            app.mesh_stack_event(ui, toggle, &list.unwrap().ops);
        });
    });
    assert_eq!(eyes(&app), [true; 4], "{}", app.status);
    // The graph's menu does the same.
    end(&mut app);
    let g = graph(&app, id);
    let n = g.node(&key(ops[2])).unwrap();
    app.stack_run(super::stack_menu::enable_lines(&g, &BTreeSet::new(), n));
    assert_eq!(eyes(&app), [true, true, true, false], "{}", app.status);
}
