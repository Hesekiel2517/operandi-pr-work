//! Node graph 4.1 part B (#1403): a mesh item's Mesh Stack on the
//! Schematic panel (`stack_canvas.rs`).
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{BoxId, PortRef, Side};
use crate::nodes::schematic_editor::LEVEL_UP;
use crate::nodes::schematic_instances::Domain;
use crate::tests::box_app;
use operandi_core::Command;
use operandi_core::stack_level;

const CUBE: &str = "prim.cube.item";

/// The app with a mesh whose stack has `n` steps; the item and its steps.
fn stacked(n: usize) -> (crate::Operandi, u64, Vec<u64>) {
    let mut app = box_app();
    app.editor.scene.new_mesh().unwrap();
    let id = app.editor.scene.items.last().unwrap().id;
    app.editor.scene.selection.item = Some(id);
    for _ in 0..n {
        app.editor
            .dispatch(Command::MeshOpCreate(CUBE.into()))
            .unwrap();
    }
    let ops = ops(&app, id);
    (app, id, ops)
}

fn ops(app: &crate::Operandi, id: u64) -> Vec<u64> {
    app.editor
        .scene
        .item(id)
        .and_then(|i| i.mesh_stack.as_ref())
        .map_or_else(Vec::new, |s| s.ops.iter().map(|o| o.id).collect())
}

fn domain(app: &crate::Operandi) -> Domain {
    app.schematics.get(app.schematics.current()).unwrap().domain
}

/// Runs one canvas event the way the level's body does.
fn event(app: &mut crate::Operandi, id: u64, e: CanvasEvent) {
    let g = stack_level::build(&app.editor, id).unwrap();
    let mut lines = Vec::new();
    app.stack_event(&g, &stack_level::address(id), id, e, &mut lines);
    app.stack_run(lines);
}

fn port(node: &str, side: Side) -> PortRef {
    PortRef::new(node, stack_level::MESH, side)
}

#[test]
fn ng153_a_mesh_stack_opens_as_a_level_and_the_go_out_key_leaves_it() {
    let (mut app, id, _) = stacked(2);
    let name = app.editor.scene.item(id).unwrap().name.clone();
    app.execute(&format!("operandi.graph.openLevel level:stack:{id}"));
    assert_eq!(domain(&app), Domain::Stack, "{}", app.status);
    assert_eq!(app.schematic.stack.item, Some(id));
    assert_eq!(app.schematic_path().text(), format!("Scene › {name} Stack"));
    app.execute(LEVEL_UP);
    assert_eq!(domain(&app), Domain::Rig);
    // A mesh without a stack has no level.
    app.editor.scene.new_mesh().unwrap();
    let plain = app.editor.scene.items.last().unwrap().id;
    app.execute(&format!("operandi.graph.openLevel level:stack:{plain}"));
    assert_eq!(app.status, format!("There is no level stack:{plain}"));
    assert_eq!(domain(&app), Domain::Rig);
}

#[test]
fn ng280_the_canvas_draws_the_chain_with_the_eye_and_locks() {
    let (mut app, id, ops) = stacked(2);
    app.execute(&format!(
        "deformer.enable deformer:op:{id}:{} enable:false",
        ops[0]
    ));
    let g = stack_level::build(&app.editor, id).unwrap();
    let ctx = eframe::egui::Context::default();
    let mut model = None;
    let _ = ctx.run(Default::default(), |ctx| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            model = Some(super::stack_canvas::stack_model(
                ui,
                &g,
                &Default::default(),
                None,
            ));
        });
    });
    let model = model.unwrap();
    let ids: Vec<&str> = model.boxes.iter().map(|b| b.id.0.as_str()).collect();
    let (a, b) = (format!("op:{}", ops[0]), format!("op:{}", ops[1]));
    assert_eq!(ids, ["base", a.as_str(), b.as_str(), "result"]);
    assert_eq!(model.wires.len(), 3);
    assert!(model.boxes[0].look.locked, "Base Mesh is locked");
    assert!(
        model.boxes[1].title.ends_with("(off)"),
        "{}",
        model.boxes[1].title
    );
    assert!(
        model.boxes.windows(2).all(|w| w[0].rect[0] < w[1].rect[0]),
        "left to right in stack order"
    );
    assert!(model.boxes.iter().all(|b| !b.movable));
}

#[test]
fn ng280_a_wire_dropped_on_the_chain_moves_the_step_in_one_undo_step() {
    let (mut app, id, ops) = stacked(3);
    let undo = app.editor.history.undo.len();
    let (a, c) = (format!("op:{}", ops[0]), format!("op:{}", ops[2]));
    event(
        &mut app,
        id,
        CanvasEvent::WireDropped {
            from: port(&c, Side::Output),
            lifted: None,
            drop: WireDrop::Compatible {
                to: port(&a, Side::Input),
            },
        },
    );
    assert_eq!(
        ops_now(&app, id),
        [ops[2], ops[0], ops[1]],
        "{}",
        app.status
    );
    assert_eq!(app.editor.history.undo.len(), undo + 1);
    // Drawn from the input end, the wire runs the same way.
    event(
        &mut app,
        id,
        CanvasEvent::WireDropped {
            from: port(&c, Side::Input),
            lifted: None,
            drop: WireDrop::Compatible {
                to: port("base", Side::Output),
            },
        },
    );
    assert_eq!(ops_now(&app, id), [ops[2], ops[0], ops[1]]);
}

fn ops_now(app: &crate::Operandi, id: u64) -> Vec<u64> {
    ops(app, id)
}

#[test]
fn ng287_clicking_a_step_selects_its_row_and_delete_deletes_it() {
    let (mut app, id, ops) = stacked(2);
    let key = format!("op:{}", ops[0]);
    event(
        &mut app,
        id,
        CanvasEvent::Clicked(Hits {
            node: Some(BoxId::new(&key)),
            ..Hits::default()
        }),
    );
    let row = app.editor.meshop_row.expect("a row");
    assert_eq!((row.item, row.op), (id, Some(ops[0])));
    event(&mut app, id, CanvasEvent::DeleteKey { backspace: false });
    assert_eq!(ops_now(&app, id), [ops[1]], "{}", app.status);
    // Base Mesh's row.
    event(
        &mut app,
        id,
        CanvasEvent::Clicked(Hits {
            node: Some(BoxId::new("base")),
            ..Hits::default()
        }),
    );
    assert_eq!(app.editor.meshop_row.map(|r| r.op), Some(None));
}

#[test]
fn the_mesh_stack_panels_graph_button_shows_the_level() {
    let (mut app, id, _) = stacked(1);
    app.stack_open_graph(id);
    assert_eq!(domain(&app), Domain::Stack, "{}", app.status);
    assert_eq!(app.schematic.stack.item, Some(id));
}

/// The base mesh's polygon count.
fn base_polys(app: &crate::Operandi, id: u64) -> usize {
    app.editor.scene.item(id).unwrap().mesh.faces.len()
}

#[test]
fn ng288_right_click_opens_the_menu_on_the_node_under_the_pointer() {
    let (mut app, id, ops) = stacked(1);
    let key = format!("op:{}", ops[0]);
    let screen = eframe::egui::pos2(40., 50.);
    event(
        &mut app,
        id,
        CanvasEvent::ContextMenu {
            hits: Hits {
                node: Some(BoxId::new(&key)),
                ..Hits::default()
            },
            page: eframe::egui::Pos2::ZERO,
            screen,
        },
    );
    assert_eq!(app.schematic.stack.menu, Some((Some(key), screen)));
}

#[test]
fn ng288_freeze_bakes_the_step_and_those_below_and_keeps_later_steps_live() {
    let (mut app, id, ops) = stacked(3);
    let before = base_polys(&app, id);
    let mark = app.editor.history_mark();
    app.stack_run(vec![super::stack_menu::freeze_line(
        id,
        &format!("op:{}", ops[1]),
    )]);
    assert_eq!(ops_now(&app, id), [ops[2]], "{}", app.status);
    assert!(
        base_polys(&app, id) > before,
        "the two cubes are in the Base Mesh"
    );
    assert_eq!(app.editor.steps_since(mark), 1, "one undo step");
    app.editor.dispatch(Command::Undo).unwrap();
    assert_eq!(ops_now(&app, id), ops);
    assert_eq!(base_polys(&app, id), before);
}

#[test]
fn ng288_freezing_the_top_step_flattens_the_whole_stack() {
    let (mut app, id, ops) = stacked(2);
    app.execute(&format!("operandi.graph.openLevel level:stack:{id}"));
    assert_eq!(domain(&app), Domain::Stack, "{}", app.status);
    app.stack_run(vec![super::stack_menu::freeze_line(
        id,
        &format!("op:{}", ops[1]),
    )]);
    assert!(ops_now(&app, id).is_empty(), "{}", app.status);
    // Nothing left to show: back out to the rig page.
    assert_eq!(domain(&app), Domain::Rig);
}

#[test]
fn ng288a_the_menus_stash_line_stores_the_mesh_and_titles_the_step() {
    let (mut app, id, _) = stacked(1);
    app.editor
        .dispatch(Command::MeshOpCreate(
            operandi_core::meshop_stash::STASH_ID.into(),
        ))
        .unwrap();
    let stash = *ops(&app, id).last().unwrap();
    let key = format!("op:{stash}");
    app.stack_run(vec![super::stack_menu::stash_line(id, &key, false)]);
    let g = stack_level::build(&app.editor, id).unwrap();
    assert_eq!(g.node(&key).unwrap().notes, ["stashed"], "{}", app.status);
    app.stack_run(vec![super::stack_menu::stash_line(id, &key, true)]);
    let g = stack_level::build(&app.editor, id).unwrap();
    assert!(g.node(&key).unwrap().notes.is_empty());
}
