//! Grouping rows in place (meshop_group_rows.rs, MSS-80..82): picked rows
//! become a group where they were, a group row turns back into its rows,
//! and rows move into and out of groups; never a group inside itself.
use crate::mesh_stack_tools::{add, add_falloff, cube, ok, with_base};
use glam::DVec3;
use operandi_core::mesh_stack::MeshOp;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::{Blend, SelKind, SelOp};
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_core::*;
use serde_json::json;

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
    let s = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let op = s.ops[1].id;
    (e, id, OpRef { item: id, op })
}
fn op(e: &Editor, r: OpRef) -> &MeshOp {
    let s = e.scene.item(r.item).unwrap().mesh_stack.as_ref().unwrap();
    &s.ops[s.index_of(r.op).unwrap()]
}
fn sel(e: &mut Editor, r: OpRef, edit: SelOpEdit) -> Result<()> {
    e.dispatch(Command::MeshOpSelOp { op: r, edit })
}
fn index(text: &str) -> SelOp {
    SelOp::new(SelKind::Index {
        index: text.into(),
        made_on: None,
    })
}
/// The op's rows' items, bottom first.
fn items(e: &Editor, r: OpRef) -> Vec<u64> {
    op(e, r).selection.iter().map(|l| l.item).collect()
}
fn group_items(e: &Editor, g: u64) -> Vec<u64> {
    match &e.scene.selection_items.get(g).unwrap().kind {
        SelKind::Group { rows, .. } => rows.iter().map(|l| l.item).collect(),
        _ => panic!("a group"),
    }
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

/// Group: the picked rows become one group row where the lowest was,
/// keeping their order and settings and the result; Ungroup puts them
/// back; both undo.
#[test]
fn rows_group_in_place_and_ungroup() {
    let (mut e, mesh, tri) = stack();
    sel(&mut e, tri, SelOpEdit::Add(index("0-1"))).unwrap();
    let sub = SelOp {
        blend: Blend::Subtract,
        ..index("1")
    };
    sel(&mut e, tri, SelOpEdit::Add(sub)).unwrap();
    sel(&mut e, tri, SelOpEdit::Add(index("4"))).unwrap();
    let before = items(&e, tri);
    // {0, 4} picked.
    assert_eq!(faces(&e, mesh), 6 + 2);
    sel(&mut e, tri, SelOpEdit::Group(None, vec![1, 0])).unwrap();
    let now = items(&e, tri);
    assert_eq!(now.len(), 2);
    assert_eq!(now[1], before[2], "the row above stays above");
    let g = now[0];
    assert_eq!(group_items(&e, g), before[..2]);
    assert_eq!(faces(&e, mesh), 6 + 2, "the same result");
    // Ungroup: back as they were.
    sel(&mut e, tri, SelOpEdit::Ungroup(None, 0)).unwrap();
    assert_eq!(items(&e, tri), before);
    assert_eq!(op(&e, tri).selection[1].blend, Blend::Subtract);
    assert_eq!(faces(&e, mesh), 6 + 2);
    assert!(
        e.scene.selection_items.get(g).is_some(),
        "the group item stays, as a removed row's does (MSS-22)"
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(items(&e, tri), now);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(items(&e, tri), before);
    // Nothing picked, or a row that isn't there, is refused.
    assert!(sel(&mut e, tri, SelOpEdit::Group(None, vec![])).is_err());
    assert!(sel(&mut e, tri, SelOpEdit::Group(None, vec![3])).is_err());
    assert!(
        sel(&mut e, tri, SelOpEdit::Ungroup(None, 0)).is_err(),
        "not a group"
    );
}

/// Rows move into a group and back out, in order; a group can't move
/// into itself or a group it holds (MSS-81); rows group inside a group.
#[test]
fn rows_move_into_and_out_of_groups() {
    let (mut e, _mesh, tri) = stack();
    for t in ["0", "1", "2"] {
        sel(&mut e, tri, SelOpEdit::Add(index(t))).unwrap();
    }
    let rows = items(&e, tri);
    sel(&mut e, tri, SelOpEdit::Group(None, vec![2])).unwrap();
    let g = items(&e, tri)[2];
    let move_in = SelOpEdit::Transfer {
        from: None,
        rows: vec![0, 1],
        to: Some(g),
        at: 0,
    };
    sel(&mut e, tri, move_in).unwrap();
    assert_eq!(items(&e, tri), [g]);
    assert_eq!(group_items(&e, g), [rows[0], rows[1], rows[2]]);
    let into_itself = SelOpEdit::Transfer {
        from: None,
        rows: vec![0],
        to: Some(g),
        at: 0,
    };
    assert!(sel(&mut e, tri, into_itself).is_err());
    // A group inside the group; the outer one can't go into it.
    sel(&mut e, tri, SelOpEdit::Group(Some(g), vec![1, 2])).unwrap();
    let inner = group_items(&e, g)[1];
    assert_eq!(group_items(&e, inner), [rows[1], rows[2]]);
    let outer_in = SelOpEdit::Transfer {
        from: None,
        rows: vec![0],
        to: Some(inner),
        at: 0,
    };
    assert!(sel(&mut e, tri, outer_in).is_err());
    // Out again, on top of the op's rows.
    let out = SelOpEdit::Transfer {
        from: Some(inner),
        rows: vec![1],
        to: None,
        at: 1,
    };
    sel(&mut e, tri, out).unwrap();
    assert_eq!(items(&e, tri), [g, rows[2]]);
    assert_eq!(group_items(&e, inner), [rows[1]]);
    // Within one list it reorders.
    let reorder = SelOpEdit::Transfer {
        from: None,
        rows: vec![1],
        to: None,
        at: 0,
    };
    sel(&mut e, tri, reorder).unwrap();
    assert_eq!(items(&e, tri), [rows[2], g]);
}

/// Weight 2/3 at the cube's top (y = 0.5) and 1/3 at its bottom.
fn along_y() -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(0., 1.5, 0.),
        end: DVec3::new(0., -1.5, 0.),
        ..Default::default()
    })
}
/// The same along X.
fn along_x() -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(1.5, 0., 0.),
        end: DVec3::new(-1.5, 0., 0.),
        ..Default::default()
    })
}
fn fall(e: &mut Editor, edit: FalloffEdit) -> Result<()> {
    e.dispatch(Command::MeshOpFalloff(Box::new(edit)))
}
/// Each cube corner's weight, from how far a Push moved it.
fn weights(e: &Editor, item: u64) -> Vec<f64> {
    let c = cube();
    ok(e, item)
        .vertices
        .iter()
        .zip(&c.vertices)
        .map(|(p, was)| p.distance(*was) / (was.length() * 0.2))
        .collect()
}
fn close(got: &[f64], want: &[f64], what: &str) {
    assert_eq!(got.len(), want.len());
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert!((g - w).abs() < 1e-9, "{what}: point {i}: got {g}, want {w}");
    }
}
fn chain(e: &Editor, op: OpRef) -> Vec<u64> {
    let s = e.scene.item(op.item).unwrap().mesh_stack.as_ref().unwrap();
    s.ops[s.index_of(op.op).unwrap()]
        .falloffs
        .iter()
        .map(|l| l.falloff)
        .collect()
}
fn in_group(e: &Editor, g: u64) -> Vec<u64> {
    let rows = e.scene.falloff_group(g).unwrap();
    rows.iter().map(|l| l.falloff).collect()
}

/// Falloff rows group in place with the same weights, ungroup back, and
/// move into and out of groups; never into themselves.
#[test]
fn falloff_rows_group_ungroup_and_move() {
    let (mut e, mesh) = with_base(cube());
    let op = add(
        &mut e,
        mesh,
        "xfrm.push.item",
        json!({ "dist": 0.1 * 3f64.sqrt() }),
    );
    let a = add_falloff(&mut e, op, along_y());
    let b = add_falloff(&mut e, op, along_x());
    let before = weights(&e, mesh);
    let group = FalloffEdit::Group {
        op,
        group: None,
        falloffs: vec![b, a],
    };
    fall(&mut e, group).unwrap();
    let g = chain(&e, op)[0];
    assert_eq!(in_group(&e, g), [a, b]);
    close(&weights(&e, mesh), &before, "grouped in place");
    fall(
        &mut e,
        FalloffEdit::Ungroup {
            op,
            group: None,
            falloff: g,
        },
    )
    .unwrap();
    assert_eq!(chain(&e, op), [a, b]);
    close(&weights(&e, mesh), &before, "ungrouped");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(chain(&e, op), [g]);
    // Out of the group, on top; then back in at its bottom.
    let out = FalloffEdit::Transfer {
        op,
        from: Some(g),
        falloffs: vec![b],
        to: None,
        position: 1,
    };
    fall(&mut e, out).unwrap();
    assert_eq!((chain(&e, op), in_group(&e, g)), (vec![g, b], vec![a]));
    let back = FalloffEdit::Transfer {
        op,
        from: None,
        falloffs: vec![b],
        to: Some(g),
        position: 0,
    };
    fall(&mut e, back).unwrap();
    assert_eq!((chain(&e, op), in_group(&e, g)), (vec![g], vec![b, a]));
    let itself = FalloffEdit::Transfer {
        op,
        from: None,
        falloffs: vec![g],
        to: Some(g),
        position: 0,
    };
    assert!(fall(&mut e, itself).is_err());
}

/// A new group row never copies a grouped row's Blend: it starts as a new
/// row does (Add), whatever the lowest grouped row had (MSS-Q11).
#[test]
fn a_new_group_row_starts_with_new_row_settings() {
    let (mut e, _mesh, tri) = stack();
    sel(&mut e, tri, SelOpEdit::Add(index("0"))).unwrap();
    let sub = SelOp {
        blend: Blend::Subtract,
        invert: true,
        ..index("1")
    };
    sel(&mut e, tri, SelOpEdit::Add(sub)).unwrap();
    sel(&mut e, tri, SelOpEdit::Group(None, vec![1])).unwrap();
    let row = &op(&e, tri).selection[1];
    assert_eq!(
        (row.blend, row.invert, row.enable),
        (Blend::Add, false, true)
    );
    let g = row.item;
    let inner = match &e.scene.selection_items.get(g).unwrap().kind {
        SelKind::Group { rows, .. } => rows[0].clone(),
        _ => panic!("a group"),
    };
    assert_eq!(
        (inner.blend, inner.invert),
        (Blend::Subtract, true),
        "kept inside"
    );
}
