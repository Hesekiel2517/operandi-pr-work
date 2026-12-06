//! Falloff groups (BEHAVIOR-MESHOP-SELECTIONS MSS-80..82,
//! meshop_falloff_groups.rs): a group's rows blend into one weight that
//! blends in with the group row's own settings.
use crate::mesh_stack_tools::{add, add_falloff, cube, ok, with_base};
use glam::DVec3;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_tool_chain::{FalloffEdit, FalloffKind};
use operandi_core::*;
use serde_json::json;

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
fn edit(e: &mut Editor, edit: FalloffEdit) -> Result<()> {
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
/// A cube with a Push and a new, empty falloff group in its Falloffs.
fn grouped() -> (Editor, u64, OpRef, u64) {
    let (mut e, id) = with_base(cube());
    let op = add(
        &mut e,
        id,
        "xfrm.push.item",
        json!({ "dist": 0.1 * 3f64.sqrt() }),
    );
    edit(&mut e, FalloffEdit::AddGroup { op }).unwrap();
    let group = e.scene.items.last().unwrap().id;
    assert!(e.scene.falloff_group(group).is_some());
    (e, id, op, group)
}
/// A new falloff of `first` inside `group`; returns its item.
fn add_in(e: &mut Editor, op: OpRef, group: u64, first: Falloff) -> u64 {
    let inner = FalloffEdit::Add {
        op,
        kind: FalloffKind::Linear,
    };
    edit(
        e,
        FalloffEdit::InGroup {
            op,
            group,
            edit: Box::new(inner),
        },
    )
    .unwrap();
    let f = e.scene.items.last().unwrap().id;
    edit(
        e,
        FalloffEdit::Set {
            falloff: f,
            layers: ShapeWeights::new(first, Vec::new()).unwrap(),
        },
    )
    .unwrap();
    f
}

/// MSS-80/82: a group's rows blend like an op's; the group row's Invert
/// flips the group's result; an empty group is no falloff.
#[test]
fn a_group_blends_its_rows_into_one_weight() {
    let (mut e, mesh, op, group) = grouped();
    close(&weights(&e, mesh), &[1.; 8], "an empty group = no falloff");
    add_in(&mut e, op, group, along_y());
    add_in(&mut e, op, group, along_x());
    let grouped = weights(&e, mesh);
    // The same two falloffs straight on the op.
    let (mut f, mesh_b) = with_base(cube());
    let op_b = add(
        &mut f,
        mesh_b,
        "xfrm.push.item",
        json!({ "dist": 0.1 * 3f64.sqrt() }),
    );
    add_falloff(&mut f, op_b, along_y());
    add_falloff(&mut f, op_b, along_x());
    close(&grouped, &weights(&f, mesh_b), "a group = its rows");
    edit(
        &mut e,
        FalloffEdit::SetRow {
            op,
            falloff: group,
            enable: None,
            invert: Some(true),
            blend: None,
        },
    )
    .unwrap();
    let flipped: Vec<f64> = grouped.iter().map(|w| 1. - w).collect();
    close(&weights(&e, mesh), &flipped, "the group row's Invert");
    e.dispatch(Command::Undo).unwrap();
    close(&weights(&e, mesh), &grouped, "undone");
}

/// MSS-81: groups nest; a group can't hold itself; deleting a falloff
/// drops its row from the group; save and reopen keep it.
#[test]
fn falloff_groups_nest_and_never_hold_themselves() {
    let (mut e, mesh, op, outer) = grouped();
    let link = |falloff| FalloffEdit::Link { op, falloff };
    let in_group = |group, inner| FalloffEdit::InGroup {
        op,
        group,
        edit: Box::new(inner),
    };
    edit(&mut e, FalloffEdit::AddGroup { op }).unwrap();
    let inner = e.scene.items.last().unwrap().id;
    // Take the inner group off the op and into the outer one.
    edit(&mut e, FalloffEdit::Unlink { op, falloff: inner }).unwrap();
    edit(&mut e, in_group(outer, link(inner))).unwrap();
    let ramp = add_in(&mut e, op, inner, along_y());
    let only_ramp = weights(&e, mesh);
    assert!(
        only_ramp.iter().any(|w| (w - 1.).abs() > 0.1),
        "{only_ramp:?}"
    );
    assert!(edit(&mut e, in_group(outer, link(outer))).is_err());
    assert!(
        edit(&mut e, in_group(inner, link(outer))).is_err(),
        "through another group"
    );
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back, e.scene);
    e.scene.select_item(Some(ramp));
    e.dispatch(Command::DeleteItem).unwrap();
    assert!(e.scene.item(ramp).is_none(), "{:?}", e.scene.selection.item);
    assert_eq!(e.scene.falloff_group(inner).unwrap().len(), 0);
    close(&weights(&e, mesh), &[1.; 8], "groups with nothing on");
}
