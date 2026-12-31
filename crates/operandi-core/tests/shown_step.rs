//! #3080: with a lower row picked and the finished result hidden, a change
//! runs only the steps up to that row while dragging; the rest follow.
use operandi_core::mesh_stack::{Evaluated, Interaction};
use operandi_core::mesh_stack_editor::{OpRef, OpRow};
use operandi_core::mesh_stack_selection::StackLevel;
use operandi_core::{Command, Editor};
use serde_json::json;

/// A cube, then two steps above it; the cube's row picked, its result
/// up to date, and stacks running in the background as in the app.
fn cube_below_two() -> (Editor, u64, Vec<u64>) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items[0].id;
    for t in [
        "prim.cube.item",
        "subdivide.tool.item",
        "subdivide.tool.item",
    ] {
        e.dispatch(Command::MeshOpCreate(t.into())).unwrap();
    }
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let ops: Vec<u64> = stack.ops.iter().map(|o| o.id).collect();
    e.mesh_stack.set_background(true, None);
    pick(&mut e, id, ops[0]);
    settle(&e, true, false);
    (e, id, ops)
}
fn pick(e: &mut Editor, item: u64, op: u64) {
    e.dispatch(Command::MeshOpSelect(Some(OpRow { item, op: Some(op) })))
        .unwrap();
}
/// One frame of the app: says what is shown, then draws.
fn frame(e: &Editor, hide: bool, dragging: bool) {
    e.mesh_stack.set_interaction(Interaction {
        dragging,
        defer: false,
    });
    e.sync_shown_step(hide, dragging);
    e.evaluated_display();
}
/// Frames until nothing is running any more.
fn settle(e: &Editor, hide: bool, dragging: bool) {
    for _ in 0..6 {
        frame(e, hide, dragging);
        e.mesh_stack.wait();
    }
}
fn resize(e: &mut Editor, item: u64, op: u64, r: f64) {
    let values = json!({"sizeX": 2. * r, "sizeY": 2. * r, "sizeZ": 2. * r});
    let values = values.as_object().unwrap().clone();
    let op = OpRef { item, op };
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
}
fn width(mesh: &operandi_core::Mesh) -> f64 {
    mesh.vertices.iter().map(|p| p.x).fold(0., f64::max)
}
fn shown(e: &Editor, item: u64, op: u64) -> f64 {
    let (mesh, current) = e.stack_level_mesh(item, StackLevel::Op(op)).unwrap();
    assert!(current);
    width(&mesh)
}
fn finished(e: &Editor, item: u64) -> Evaluated {
    e.stack_result(item).unwrap()
}

#[test]
fn hidden_steps_wait_for_the_end_of_a_drag() {
    let (mut e, id, ops) = cube_below_two();
    let start = finished(&e, id);
    assert!(start.current && start.statuses.len() == 3);
    let before = e.mesh_stack.op_runs();
    resize(&mut e, id, ops[0], 2.);
    settle(&e, true, true);
    assert!(
        (shown(&e, id, ops[0]) - 2.).abs() < 1e-6,
        "the view follows"
    );
    assert_eq!(e.mesh_stack.op_runs() - before, 1, "only the cube ran");
    let held = finished(&e, id);
    assert!(!held.current && held.statuses.len() == 3, "the last result");
    let shape = e.evaluated_display().unwrap();
    assert!((width(&shape.item(id).unwrap().mesh.to_owned_value()) - 2.).abs() < 1e-6);

    // The mouse-up: the rest runs, on the cube that is there already.
    let (mesh, _) = e.stack_level_mesh(id, StackLevel::Op(ops[0])).unwrap();
    settle(&e, true, false);
    assert_eq!(e.mesh_stack.op_runs() - before, 3);
    let end = finished(&e, id);
    assert!(end.current && width(&end.mesh) > 1.5);
    let (same, _) = e.stack_level_mesh(id, StackLevel::Op(ops[0])).unwrap();
    assert!(
        operandi_core::Shared::same(&mesh, &same),
        "no second upload"
    );
}

#[test]
fn a_shown_result_still_follows_the_drag() {
    // Hide off draws the finished result as a ghost.
    let (mut e, id, ops) = cube_below_two();
    resize(&mut e, id, ops[0], 2.);
    settle(&e, false, true);
    assert!(finished(&e, id).current);
    // The top row picked shows the finished result itself.
    pick(&mut e, id, ops[2]);
    resize(&mut e, id, ops[0], 3.);
    settle(&e, true, true);
    assert!(finished(&e, id).current);
}

#[test]
fn a_mesh_that_reads_the_result_still_follows_the_drag() {
    let (mut e, id, ops) = cube_below_two();
    e.scene.new_mesh().unwrap();
    let reader = e.scene.items.last().unwrap().id;
    e.scene.select_item(Some(reader));
    e.dispatch(Command::MeshOpCreate("pmodel.meshmerge".into()))
        .unwrap();
    let stack = e.scene.item(reader).unwrap().mesh_stack.as_ref().unwrap();
    let op = OpRef {
        item: reader,
        op: stack.ops[0].id,
    };
    let values = json!({"sources": [id]}).as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    e.scene.select_item(Some(id));
    pick(&mut e, id, ops[0]);
    settle(&e, true, false);
    resize(&mut e, id, ops[0], 2.);
    settle(&e, true, true);
    let merged = finished(&e, reader);
    assert!(merged.current && width(&merged.mesh) > 1.5);
}

#[test]
fn picking_another_row_or_deleting_the_picked_step_shows_the_right_mesh() {
    let (mut e, id, ops) = cube_below_two();
    resize(&mut e, id, ops[0], 2.);
    settle(&e, true, true);
    pick(&mut e, id, ops[1]);
    settle(&e, true, true);
    let (mesh, current) = e.stack_level_mesh(id, StackLevel::Op(ops[1])).unwrap();
    assert!(current && width(&mesh) > 1.5);
    // Renders and exports never use a held-back result.
    let item = e.scene.item(id).unwrap();
    let now = e.mesh_stack.current(&e.scene, item).unwrap();
    assert!(now.current && width(&now.mesh) > 1.5);
    e.dispatch(Command::MeshOpDelete(vec![OpRef {
        item: id,
        op: ops[1],
    }]))
    .unwrap();
    settle(&e, true, false);
    let left = finished(&e, id);
    assert!(left.current && left.statuses.len() == 2);
}
