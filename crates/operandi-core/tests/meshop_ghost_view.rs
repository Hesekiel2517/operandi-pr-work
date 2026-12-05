//! Ghosted view and the Base Mesh row (BEHAVIOR-MESHOP-SELECTIONS v1.2
//! MSS-102..109, GitHub #494).
use operandi_core::mesh_stack_editor::{OpRef, OpRow, SelOpEdit};
use operandi_core::mesh_stack_selection::StackLevel;
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::{Command, Editor, Mode};

/// A mesh with a Cube op and a Triangulate above it holding one Select
/// by Index row.
fn stack() -> (Editor, OpRef, OpRef) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items.last().unwrap().id;
    let cube = add(&mut e, item, "prim.cube.item");
    let tri = add(&mut e, item, "pmodel.triangulate.item");
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Index {
            index: "0".into(),
            made_on: None,
        })),
    })
    .unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    (e, cube, tri)
}
fn add(e: &mut Editor, item: u64, type_id: &str) -> OpRef {
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpCreate(type_id.into())).unwrap();
    OpRef {
        item,
        op: e.meshop_row.unwrap().op.unwrap(),
    }
}
fn pick(e: &mut Editor, r: OpRef) {
    e.dispatch(Command::MeshOpSelect(Some(OpRow {
        item: r.item,
        op: Some(r.op),
    })))
    .unwrap();
}

/// MSS-103/108: the full result is ghosted only while the view shows a
/// level below it.
#[test]
fn the_result_is_ghosted_below_the_top() {
    let (mut e, cube, tri) = stack();
    let item = cube.item;
    e.dispatch(Command::MeshOpSelect(None)).unwrap();
    assert!(!e.stack_ghosted(item), "no row picked: the result itself");
    pick(&mut e, tri);
    assert!(!e.stack_ghosted(item), "the top op is the result");
    pick(&mut e, cube);
    assert!(e.stack_ghosted(item), "a lower op");
    e.meshop_select_row(Some((tri, 0)), false).unwrap();
    assert!(
        e.stack_ghosted(item),
        "a selection row of the top op: its input"
    );
    e.dispatch(Command::MeshOpEditBase { item, on: true })
        .unwrap();
    assert!(e.stack_ghosted(item), "Edit Base Mesh");
}

/// MSS-102 (provisional MSS-Q16): with Ghosted view off a lower row
/// doesn't isolate its level; MSS-106: Edit Base Mesh turns it back on.
#[test]
fn ghosted_view_off_shows_the_result() {
    let (mut e, cube, _) = stack();
    let item = cube.item;
    pick(&mut e, cube);
    assert_eq!(e.stack_level(item), Some(StackLevel::Op(cube.op)));
    e.set_ghosted_view(item, false);
    assert!(!e.ghosted_view(item));
    assert_eq!(e.stack_level(item), Some(StackLevel::Top));
    assert!(!e.stack_ghosted(item));
    e.dispatch(Command::MeshOpEditBase { item, on: true })
        .unwrap();
    assert!(e.ghosted_view(item));
}

/// MSS-107: Edit Base Mesh leaves a component mode on; picking another
/// row of the list (an op or a selection row) leaves it.
#[test]
fn edit_base_mesh_is_the_base_row() {
    let (mut e, cube, tri) = stack();
    let item = cube.item;
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::MeshOpEditBase { item, on: true })
        .unwrap();
    assert_eq!(e.base_edit, Some(item));
    assert_eq!(e.scene.selection.mode, Mode::Polygon);
    assert_eq!(e.meshop_row, Some(OpRow { item, op: None }));
    pick(&mut e, cube);
    assert_eq!(e.base_edit, None, "an op row");
    e.dispatch(Command::MeshOpEditBase { item, on: true })
        .unwrap();
    e.meshop_select_row(Some((tri, 0)), false).unwrap();
    assert_eq!(e.base_edit, None, "a selection row");
}
