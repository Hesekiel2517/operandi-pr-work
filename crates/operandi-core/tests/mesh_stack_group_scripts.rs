//! Group rows from scripts (MSS-80..82, MSS-Q10): `selop.create`,
//! `selop.edit`, `selop.group` / `selop.ungroup` and the `meshop.falloff*`
//! commands with `group:<id>`, plus Convert from / Tight Conversion set
//! by `selop.edit` while they're off.
use crate::mesh_stack_tools::{add, add_falloff, cube, with_base};
use glam::DVec3;
use operandi_core::mesh_stack::MeshOp;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_selection::{Blend, SelKind};
use operandi_core::meshop_types::SelElement;
use operandi_core::*;
use serde_json::{Value, json};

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
fn run(e: &mut Editor, name: &str, a: Value) -> Result<()> {
    operandi_core::command_exec::run(e, name, a.as_object().unwrap()).map(|_| ())
}
fn op(e: &Editor, r: OpRef) -> &MeshOp {
    let s = e.scene.item(r.item).unwrap().mesh_stack.as_ref().unwrap();
    &s.ops[s.index_of(r.op).unwrap()]
}
fn items(e: &Editor, r: OpRef) -> Vec<u64> {
    op(e, r).selection.iter().map(|l| l.item).collect()
}
fn group_rows(e: &Editor, g: u64) -> Vec<operandi_core::meshop_selection_items::SelLink> {
    match &e.scene.selection_items.get(g).unwrap().kind {
        SelKind::Group { rows, .. } => rows.clone(),
        _ => panic!("a group"),
    }
}
fn faces(e: &Editor, item: u64) -> usize {
    e.mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap()
        .mesh
        .faces
        .len()
}
fn index_row(e: &mut Editor, r: OpRef, group: Option<u64>, text: &str) {
    let mut a = json!({ "type": "index.selop.item", "item": r.text() });
    if let Some(g) = group {
        a["group"] = json!(g);
    }
    run(e, "selop.create", a).unwrap();
    let n = match group {
        Some(g) => group_rows(e, g).len(),
        None => items(e, r).len(),
    } - 1;
    let mut a = json!({ "item": r.text(), "index": n, "values": { "index": text } });
    if let Some(g) = group {
        a["group"] = json!(g);
    }
    run(e, "selop.edit", a).unwrap();
}

/// A script makes a selection group, fills it, edits a row inside it,
/// groups and ungroups rows in place; every step undoes.
#[test]
fn scripts_build_and_edit_selection_groups() {
    let (mut e, mesh, tri) = stack();
    let at = tri.text();
    run(
        &mut e,
        "selop.create",
        json!({ "type": "operandi.group.selop", "item": at }),
    )
    .unwrap();
    let g = items(&e, tri)[0];
    assert!(group_rows(&e, g).is_empty());
    // An empty group counts as no rows: the whole mesh (MSS-82).
    assert_eq!(faces(&e, mesh), 12);
    index_row(&mut e, tri, Some(g), "0-1");
    index_row(&mut e, tri, Some(g), "1");
    assert_eq!(group_rows(&e, g).len(), 2);
    assert!(items(&e, tri) == [g], "the rows went into the group");
    // Bottom {0, 1}, then Add {1} on top (a new row's Blend): two quads.
    assert_eq!(faces(&e, mesh), 6 + 2);
    run(
        &mut e,
        "selop.edit",
        json!({ "item": at, "group": g, "index": 1, "values": { "blendmode": "subtract" } }),
    )
    .unwrap();
    assert_eq!(group_rows(&e, g)[1].blend, Blend::Subtract);
    assert_eq!(faces(&e, mesh), 6 + 1);
    // Ungroup in place, then group again.
    run(&mut e, "selop.ungroup", json!({ "item": at, "index": 0 })).unwrap();
    assert_eq!(items(&e, tri).len(), 2);
    assert_eq!(faces(&e, mesh), 6 + 1, "the same result");
    run(&mut e, "selop.group", json!({ "item": at, "rows": "0,1" })).unwrap();
    assert_eq!(items(&e, tri).len(), 1);
    assert_eq!(faces(&e, mesh), 6 + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(items(&e, tri).len(), 2);
    // Removing a group's row by script.
    e.dispatch(Command::Undo).unwrap();
    run(
        &mut e,
        "selop.edit",
        json!({ "item": at, "group": g, "index": 0, "remove": true }),
    )
    .unwrap();
    assert_eq!(group_rows(&e, g).len(), 1);
    // Only Subtract {1} left: nothing picked after an empty start.
    assert_eq!(faces(&e, mesh), 6);
}

/// Bad group arguments are refused and leave the scene as it was.
#[test]
fn bad_group_script_arguments_are_refused() {
    let (mut e, _mesh, tri) = stack();
    let at = tri.text();
    index_row(&mut e, tri, None, "0");
    let before = e.scene.clone();
    let not_a_group = items(&e, tri)[0];
    for (name, a) in [
        (
            "selop.create",
            json!({ "type": "index.selop.item", "item": at, "group": 999 }),
        ),
        (
            "selop.edit",
            json!({ "item": at, "group": not_a_group, "index": 0, "values": { "enable": false } }),
        ),
        ("selop.group", json!({ "item": at, "rows": "" })),
        ("selop.group", json!({ "item": at, "rows": "a,b" })),
        ("selop.group", json!({ "item": at, "rows": [5] })),
        ("selop.ungroup", json!({ "item": at, "index": 0 })),
        ("selop.create", json!({ "type": "nope", "item": at })),
    ] {
        assert!(run(&mut e, name, a.clone()).is_err(), "{name} {a}");
        assert_eq!(e.scene, before, "{name} {a}");
    }
}

/// `selop.edit` sets Convert from and Tight Conversion while they're off,
/// when the row's saved form leaves them out (MSS-70, GitHub #502).
#[test]
fn scripts_turn_on_convert_from_and_tight_conversion() {
    let (mut e, _mesh, tri) = stack();
    let at = tri.text();
    index_row(&mut e, tri, None, "0");
    run(
        &mut e,
        "selop.edit",
        json!({ "item": at, "index": 0, "values": { "convertfrom": "edge", "tightconvert": true } }),
    )
    .unwrap();
    let row = &op(&e, tri).selection[0];
    assert_eq!(row.convert, Some(SelElement::Edge));
    assert!(row.tight);
    e.dispatch(Command::Undo).unwrap();
    let row = &op(&e, tri).selection[0];
    assert_eq!((row.convert, row.tight), (None, false));
}

/// Falloff groups from scripts: add one, fill it, set a row inside it,
/// group and ungroup rows in place.
#[test]
fn scripts_build_and_edit_falloff_groups() {
    let (mut e, mesh) = with_base(cube());
    let op = add(
        &mut e,
        mesh,
        "xfrm.push.item",
        json!({ "dist": 0.1 * 3f64.sqrt() }),
    );
    let at = op.text();
    let chain = |e: &Editor| -> Vec<u64> {
        let s = e.scene.item(op.item).unwrap().mesh_stack.as_ref().unwrap();
        s.ops[s.index_of(op.op).unwrap()]
            .falloffs
            .iter()
            .map(|l| l.falloff)
            .collect()
    };
    let in_group = |e: &Editor, g: u64| -> Vec<u64> {
        e.scene
            .falloff_group(g)
            .unwrap()
            .iter()
            .map(|l| l.falloff)
            .collect()
    };
    run(
        &mut e,
        "meshop.falloffAdd",
        json!({ "type": "group", "op": at }),
    )
    .unwrap();
    let g = chain(&e)[0];
    run(
        &mut e,
        "meshop.falloffAdd",
        json!({ "type": "linear", "op": at, "group": g }),
    )
    .unwrap();
    let inner = in_group(&e, g);
    assert_eq!((chain(&e), inner.len()), (vec![g], 1));
    run(
        &mut e,
        "meshop.falloffLinkSet",
        json!({ "op": at, "group": g, "falloff": inner[0], "invert": true }),
    )
    .unwrap();
    let row = e.scene.falloff_group(g).unwrap()[0];
    assert!(row.invert);
    // Group / ungroup on the op's own rows.
    let along = Falloff::Linear(LinearFalloff {
        start: DVec3::new(0., 1.5, 0.),
        end: DVec3::new(0., -1.5, 0.),
        ..Default::default()
    });
    let b = add_falloff(&mut e, op, along);
    run(
        &mut e,
        "meshop.falloffGroup",
        json!({ "op": at, "falloffs": [g, b] }),
    )
    .unwrap();
    let outer = chain(&e)[0];
    assert_eq!((chain(&e).len(), in_group(&e, outer)), (1, vec![g, b]));
    run(
        &mut e,
        "meshop.falloffUngroup",
        json!({ "op": at, "falloff": outer }),
    )
    .unwrap();
    assert_eq!(chain(&e), [g, b]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(chain(&e), [outer]);
    assert!(
        run(
            &mut e,
            "meshop.falloffAdd",
            json!({ "type": "linear", "op": at, "group": 999 }),
        )
        .is_err()
    );
}
