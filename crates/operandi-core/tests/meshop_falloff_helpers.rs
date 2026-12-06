//! Falloffs under Stack Helpers (MSS-51, meshop_falloff_helpers.rs): which
//! falloff items leave the top of the Items list, and in what order they
//! list under their mesh.
use crate::mesh_stack_tools::{add, add_falloff, cube, with_base};
use glam::DVec3;
use operandi_core::item_list::{ListFilter, list_rows};
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_core::*;
use serde_json::json;

fn along_y() -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(0., 1.5, 0.),
        end: DVec3::new(0., -1.5, 0.),
        ..Default::default()
    })
}
fn listed(e: &Editor) -> Vec<u64> {
    list_rows(&e.scene, &ListFilter::default(), &Default::default())
        .iter()
        .map(|r| r.id)
        .collect()
}

#[test]
fn only_falloffs_one_mesh_uses_leave_the_list() {
    let (mut e, mesh) = with_base(cube());
    let op = add(&mut e, mesh, "xfrm.push.item", json!({ "dist": 0.1 }));
    let a = add_falloff(&mut e, op, along_y());
    let b = add_falloff(&mut e, op, along_y());
    // Unused falloff: stays top-level.
    let loose = e
        .scene
        .add_falloff_item(None, ShapeWeights::new(along_y(), Vec::new()).unwrap())
        .unwrap();
    assert_eq!(e.scene.stack_helper_falloffs(mesh), [a, b]);
    let ids = listed(&e);
    assert!(ids.contains(&mesh) && ids.contains(&loose));
    assert!(!ids.contains(&a) && !ids.contains(&b));
    // Grouped: the group, then its rows.
    let group = FalloffEdit::Group {
        op,
        group: None,
        falloffs: vec![a, b],
    };
    e.dispatch(Command::MeshOpFalloff(Box::new(group))).unwrap();
    let g = e.scene.item(mesh).unwrap().mesh_stack.as_ref().unwrap().ops[0].falloffs[0].falloff;
    assert_eq!(e.scene.stack_helper_falloffs(mesh), [g, a, b]);
    assert!(!listed(&e).contains(&g));
    // An item parented under a falloff keeps it top-level.
    e.scene.new_mesh().unwrap();
    let child = e.scene.items.last().unwrap().id;
    e.scene.item_mut(child).unwrap().parent = Some(b);
    assert!(listed(&e).contains(&b));
    assert_eq!(e.scene.stack_helper_falloffs(mesh), [g, a]);
}
