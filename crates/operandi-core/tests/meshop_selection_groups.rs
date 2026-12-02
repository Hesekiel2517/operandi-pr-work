//! Selection groups (BEHAVIOR-MESHOP-SELECTIONS MSS-80..82,
//! meshop_selection_groups.rs): a group's rows fold into one result that
//! blends in with the group row's own settings; groups nest and share but
//! never hold themselves.
use operandi_core::mesh_stack::MeshOp;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{Blend, SelKind, SelOp};
use operandi_core::{Command, Editor, persistence};

const TRI: &str = "pmodel.triangulate.item";

/// A mesh with a Cube op (6 polygons) and a Triangulate op on it.
fn stack() -> (Editor, u64, OpRef) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.select_item(Some(id));
    e.dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    e.dispatch(Command::MeshOpCreate(TRI.into())).unwrap();
    let op = op_ids(&e, id)[1];
    (e, id, OpRef { item: id, op })
}
fn op_ids(e: &Editor, item: u64) -> Vec<u64> {
    let s = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap();
    s.ops.iter().map(|o| o.id).collect()
}
fn op(e: &Editor, r: OpRef) -> &MeshOp {
    let s = e.scene.item(r.item).unwrap().mesh_stack.as_ref().unwrap();
    &s.ops[s.index_of(r.op).unwrap()]
}
fn edit(e: &mut Editor, r: OpRef, edit: SelOpEdit) -> operandi_core::Result<()> {
    e.dispatch(Command::MeshOpSelOp { op: r, edit })
}
fn index(text: &str) -> SelOp {
    SelOp::new(SelKind::Index {
        index: text.into(),
        made_on: None,
    })
}
fn group() -> SelOp {
    SelOp::new(SelKind::Group {
        rows: Vec::new(),
        resolved: Vec::new(),
    })
}
/// Adds a new group on top of `r`'s rows; returns its item id.
fn add_group(e: &mut Editor, r: OpRef) -> u64 {
    edit(e, r, SelOpEdit::Add(group())).unwrap();
    op(e, r).selection.last().unwrap().item
}
fn in_group(e: &mut Editor, r: OpRef, g: u64, inner: SelOpEdit) -> operandi_core::Result<()> {
    edit(e, r, SelOpEdit::InGroup(g, Box::new(inner)))
}
/// Triangulate on a cube: each picked quad becomes two triangles.
fn faces(e: &Editor, item: u64) -> usize {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
        .mesh
        .faces
        .len()
}

/// MSS-80/82: an empty group is no rows (the whole mesh); a group's rows
/// fold into one result that blends with the group row's settings.
#[test]
fn a_group_folds_its_rows_and_blends_as_one_row() {
    let (mut e, mesh, tri) = stack();
    let g = add_group(&mut e, tri);
    assert_eq!(faces(&e, mesh), 12, "an empty group = no rows");
    in_group(&mut e, tri, g, SelOpEdit::Add(index("0-3"))).unwrap();
    let sub = SelOp {
        blend: Blend::Subtract,
        ..index("1")
    };
    in_group(&mut e, tri, g, SelOpEdit::Add(sub)).unwrap();
    // Group = {0, 2, 3}.
    assert_eq!(faces(&e, mesh), 6 + 3);
    // Below the group, 4-5; the group subtracts from them... and adds.
    edit(&mut e, tri, SelOpEdit::Add(index("4-5"))).unwrap();
    edit(&mut e, tri, SelOpEdit::Move(1, 0)).unwrap();
    assert_eq!(faces(&e, mesh), 6 + 5, "4-5 then the group added");
    // The group row's own Invert: everything but {0, 2, 3} → {1, 4, 5}.
    let mut row = op(&e, tri).selection[1]
        .view(&e.scene.selection_items)
        .unwrap();
    row.invert = true;
    edit(&mut e, tri, SelOpEdit::Set(1, row)).unwrap();
    assert_eq!(faces(&e, mesh), 6 + 3);
    // All rows off: the group is skipped.
    for n in 0..2 {
        let mut r = in_group_row(&e, g, n);
        r.enable = false;
        in_group(&mut e, tri, g, SelOpEdit::Set(n, r)).unwrap();
    }
    assert_eq!(faces(&e, mesh), 6 + 2, "only 4-5");
    // One undo step per edit: the Subtract row is back on its own, so the
    // group is empty, and inverted that is every polygon.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(faces(&e, mesh), 12);
}
fn in_group_row(e: &Editor, g: u64, n: usize) -> SelOp {
    let SelKind::Group { rows, .. } = &e.scene.selection_items.get(g).unwrap().kind else {
        panic!("a group");
    };
    rows[n].view(&e.scene.selection_items).unwrap()
}

/// MSS-81: groups nest and share; a link that makes a group hold itself,
/// directly or through another group, is refused.
#[test]
fn groups_nest_share_and_never_hold_themselves() {
    let (mut e, mesh, tri) = stack();
    let outer = add_group(&mut e, tri);
    in_group(&mut e, tri, outer, SelOpEdit::Add(group())).unwrap();
    let inner = match &e.scene.selection_items.get(outer).unwrap().kind {
        SelKind::Group { rows, .. } => rows[0].item,
        _ => unreachable!(),
    };
    in_group(&mut e, tri, inner, SelOpEdit::Add(index("0-1"))).unwrap();
    assert_eq!(faces(&e, mesh), 6 + 2, "a nested group's rows reach the op");
    assert!(in_group(&mut e, tri, outer, SelOpEdit::Link(outer)).is_err());
    assert!(
        in_group(&mut e, tri, inner, SelOpEdit::Link(outer)).is_err(),
        "through another group"
    );
    // Shared with a second op, on its own row settings.
    e.dispatch(Command::MeshOpCreate(TRI.into())).unwrap();
    let second = OpRef {
        item: mesh,
        op: op_ids(&e, mesh)[2],
    };
    edit(&mut e, second, SelOpEdit::Link(outer)).unwrap();
    assert_eq!(e.scene.selection_item_users(outer), [tri, second]);
    // Saved and reopened, the same.
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
}

/// MSS-22/81: deleting the op deletes the group and the items only it
/// held; a duplicated mesh gets its own copies, rows and all.
#[test]
fn a_group_and_its_rows_are_cleaned_up_and_copied_with_the_mesh() {
    let (mut e, mesh, tri) = stack();
    let g = add_group(&mut e, tri);
    in_group(&mut e, tri, g, SelOpEdit::Add(index("0-2"))).unwrap();
    let held = match &e.scene.selection_items.get(g).unwrap().kind {
        SelKind::Group { rows, .. } => rows[0].item,
        _ => unreachable!(),
    };
    e.scene.select_item(Some(mesh));
    e.dispatch(Command::DuplicateItem).unwrap();
    let copy = e.scene.items.iter().map(|i| i.id).max().unwrap();
    let tri_b = OpRef {
        item: copy,
        op: tri.op,
    };
    let g_b = op(&e, tri_b).selection[0].item;
    assert_ne!(g, g_b);
    let held_b = match &e.scene.selection_items.get(g_b).unwrap().kind {
        SelKind::Group { rows, .. } => rows[0].item,
        _ => unreachable!(),
    };
    assert_ne!(held, held_b, "the copy's group holds its own items");
    in_group(&mut e, tri_b, g_b, SelOpEdit::Set(0, index("0"))).unwrap();
    assert_eq!(faces(&e, mesh), 6 + 3);
    assert_eq!(faces(&e, copy), 6 + 1);
    // Deleting the first op takes its group and what it held.
    e.dispatch(Command::MeshOpDelete(vec![tri])).unwrap();
    assert!(e.scene.selection_items.get(g).is_none());
    assert!(e.scene.selection_items.get(held).is_none());
    assert!(e.scene.selection_items.get(held_b).is_some());
}
