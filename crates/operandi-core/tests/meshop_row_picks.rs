//! Picking a Mesh Stack selection row apart from its op (BEHAVIOR-
//! MESHOP-SELECTIONS v1.2 MSS-94..99, GitHub #494): a picked row selects
//! on its op's input, and Select by Index's buttons edit that row.
use operandi_core::mesh_stack_editor::{IndexEdit, OpRef, OpRow, SelOpEdit};
use operandi_core::mesh_stack_selection::StackLevel;
use operandi_core::meshop_selection::{SelKind, SelOp};
use operandi_core::{Command, Component, Editor};

/// A mesh with a Cube op (6 quads) and a Triangulate above it, the
/// Triangulate holding two Select by Index rows ("0" bottom, "1" top).
fn stack() -> (Editor, OpRef, OpRef) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.items.last().unwrap().id;
    let cube = add(&mut e, item, "prim.cube.item");
    let tri = add(&mut e, item, "pmodel.triangulate.item");
    for n in ["0", "1"] {
        e.dispatch(Command::MeshOpSelOp {
            op: tri,
            edit: SelOpEdit::Add(SelOp::new(SelKind::Index {
                index: n.into(),
                made_on: None,
            })),
        })
        .unwrap();
    }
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
fn pick_row(e: &mut Editor, r: OpRef, n: usize, with_op: bool) {
    e.meshop_select_row(Some((r, n)), with_op).unwrap();
}
fn index_text(e: &Editor, r: OpRef, n: usize) -> String {
    let s = e.scene.item(r.item).unwrap().mesh_stack.as_ref().unwrap();
    let op = &s.ops[s.index_of(r.op).unwrap()];
    match op.selection[n].view(&e.scene.selection_items).unwrap().kind {
        SelKind::Index { index, .. } => index,
        _ => panic!("not an index row"),
    }
}

/// MSS-94: a row is picked on its own; picking the op lets go of it;
/// both can be picked together.
#[test]
fn rows_and_ops_are_picked_apart() {
    let (mut e, _, tri) = stack();
    pick_row(&mut e, tri, 1, false);
    assert_eq!(e.picked_sel_row(), Some((tri, 1)));
    assert_eq!(e.meshop_row, None);
    let op_row = OpRow {
        item: tri.item,
        op: Some(tri.op),
    };
    e.dispatch(Command::MeshOpSelect(Some(op_row))).unwrap();
    assert_eq!(e.picked_sel_row(), None);
    pick_row(&mut e, tri, 0, true);
    assert_eq!(e.picked_sel_row(), Some((tri, 0)));
    assert_eq!(e.meshop_row, Some(op_row));
    // A row that doesn't exist is refused.
    assert!(e.meshop_select_row(Some((tri, 5)), false).is_err());
}

/// MSS-98: a picked selection row selects on its op's input: the op
/// below, or the Base Mesh for the bottom op.
#[test]
fn a_picked_row_selects_on_its_ops_input() {
    let (mut e, cube, tri) = stack();
    pick_row(&mut e, tri, 0, false);
    assert_eq!(e.stack_level(tri.item), Some(StackLevel::Op(cube.op)));
    // Polygon 5 is a cube quad here (the triangulated result has 12).
    e.dispatch(Command::Select {
        item: tri.item,
        hit: Component::Polygon(5),
        replace: true,
        remove: false,
    })
    .unwrap();
    let s = e.stack_selection().unwrap();
    assert_eq!((s.level, s.counts[2]), (StackLevel::Op(cube.op), 6));
    // Together with its op, the row's level still wins.
    pick_row(&mut e, tri, 0, true);
    assert_eq!(e.stack_level(tri.item), Some(StackLevel::Op(cube.op)));
    // A row of a bottom op: the Base Mesh.
    e.scene.new_mesh().unwrap();
    let other = e.scene.items.last().unwrap().id;
    let bottom = add(&mut e, other, "pmodel.triangulate.item");
    e.dispatch(Command::MeshOpSelOp {
        op: bottom,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Border {})),
    })
    .unwrap();
    pick_row(&mut e, bottom, 0, false);
    assert_eq!(e.stack_level(other), Some(StackLevel::Base));
}

/// MSS-96/97: the buttons edit the picked Select by Index row, not the
/// op's bottom one; with no row picked (scripts) the bottom one, as
/// before (MSS-Q04).
#[test]
fn the_buttons_edit_the_picked_row() {
    let (mut e, _, tri) = stack();
    pick_row(&mut e, tri, 1, false);
    e.dispatch(Command::Select {
        item: tri.item,
        hit: Component::Polygon(3),
        replace: true,
        remove: false,
    })
    .unwrap();
    e.dispatch(Command::MeshOpIndex {
        op: tri,
        edit: IndexEdit::Set,
    })
    .unwrap();
    assert_eq!(index_text(&e, tri, 1), "3");
    assert_eq!(index_text(&e, tri, 0), "0");
    e.dispatch(Command::MeshOpIndex {
        op: tri,
        edit: IndexEdit::Clear,
    })
    .unwrap();
    assert_eq!(index_text(&e, tri, 1), "");
    // No row picked: the bottom row.
    e.meshop_select_row(None, false).unwrap();
    e.dispatch(Command::MeshOpIndex {
        op: tri,
        edit: IndexEdit::Clear,
    })
    .unwrap();
    assert_eq!(index_text(&e, tri, 0), "");
}

/// MSS-90/91: a picked row shows its op's rows combined from the bottom
/// up to and including it, numbered on the op's input; nothing picked,
/// nothing shown.
#[test]
fn a_picked_row_shows_the_result_up_to_it() {
    let (mut e, _, tri) = stack();
    assert_eq!(e.sel_row_result(), None);
    pick_row(&mut e, tri, 0, false);
    let (item, _, picked) = e.sel_row_result().unwrap();
    assert_eq!((item, picked), (tri.item, vec![0]));
    pick_row(&mut e, tri, 1, false);
    assert_eq!(e.sel_row_result().unwrap().2, vec![0, 1]);
}

/// #731: a picked Select by Previous Operation row shows the group it
/// names. Its groups live in reserved sets on the op's input, which the
/// level shown in the view leaves out, so the highlight found none.
#[test]
fn a_picked_previous_operation_row_shows_its_group() {
    let (mut e, cube, tri) = stack();
    e.dispatch(Command::MeshOpSelOp {
        op: tri,
        edit: SelOpEdit::Add(SelOp::new(SelKind::Previous {
            source: cube.op,
            name: "caps".into(),
        })),
    })
    .unwrap();
    let rows = e
        .scene
        .item(tri.item)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops[1]
        .selection
        .len();
    // Only the new row counts: clear the two Select by Index rows.
    for n in 0..2 {
        e.dispatch(Command::MeshOpSelOp {
            op: tri,
            edit: SelOpEdit::Set(
                n,
                SelOp::new(SelKind::Index {
                    index: String::new(),
                    made_on: None,
                }),
            ),
        })
        .unwrap();
    }
    pick_row(&mut e, tri, rows - 1, false);
    let (item, _, picked) = e.sel_row_result().expect("a result");
    assert_eq!(item, tri.item);
    // The cube's top and bottom quads.
    assert_eq!(picked.len(), 2, "{picked:?}");
}
