//! Apply in Tool Properties (research spec TPN-01..06, GitHub #545): with
//! no tool there is nothing to apply; a primitive that's picked but not
//! dragged yet is made once from the panel's values and stays picked.
use glam::DVec3;
use operandi_core::*;

fn editor() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e
}

fn polygons(e: &Editor) -> usize {
    e.scene.active().unwrap().mesh.faces.len()
}

/// Pick `tool` and give it a size, without drawing anything.
fn pick_with_size(e: &mut Editor, tool: Tool) {
    e.dispatch(Command::Activate(tool)).unwrap();
    let live = e.session.live.as_mut().unwrap();
    live.params.size = DVec3::splat(2.);
    if let Some(r) = live.params.radial.as_mut() {
        r.radius = DVec3::splat(1.);
    }
}

#[test]
fn apply_with_no_tool_changes_nothing_and_says_why() {
    let mut e = editor();
    let before = e.scene.clone();
    let error = e.dispatch(Command::Apply).unwrap_err();
    assert_eq!(error, "Pick a tool before Apply");
    assert_eq!(e.scene, before);
}

#[test]
fn apply_makes_a_picked_primitive_once_and_keeps_it_picked() {
    for tool in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
        let mut e = editor();
        pick_with_size(&mut e, tool);
        assert!(e.primitive_not_started(), "{tool:?}");
        let values = e.session.live.as_ref().unwrap().params.clone();
        e.dispatch(Command::Apply).unwrap();
        let made = polygons(&e);
        assert!(made > 0, "{tool:?} made nothing");
        // Still picked, still not started, same values: Apply works again.
        let live = e.session.live.as_ref().unwrap();
        assert_eq!((live.tool, &live.params), (tool, &values));
        assert!(e.primitive_not_started(), "{tool:?}");
        e.dispatch(Command::Apply).unwrap();
        assert_eq!(polygons(&e), 2 * made, "{tool:?}");
        // Each Apply is its own undo step.
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(polygons(&e), made, "{tool:?}");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(polygons(&e), 0, "{tool:?}");
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(polygons(&e), made, "{tool:?}");
    }
}

#[test]
fn dropping_after_apply_keeps_the_result_and_adds_nothing() {
    let mut e = editor();
    pick_with_size(&mut e, Tool::Box);
    e.dispatch(Command::Apply).unwrap();
    let applied = e.scene.clone();
    e.dispatch(Command::Drop).unwrap();
    assert!(e.session.live.is_none());
    assert_eq!(
        e.scene.active().unwrap().mesh,
        applied.active().unwrap().mesh
    );
}

#[test]
fn apply_with_no_size_is_refused_and_changes_nothing() {
    let mut e = editor();
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    e.session.live.as_mut().unwrap().params.size = DVec3::ZERO;
    let before = e.scene.clone();
    assert!(e.dispatch(Command::Apply).is_err());
    assert_eq!(e.scene, before);
    assert!(e.primitive_not_started());
}

/// Draw one `tool` of this size at this spot and Drop it.
fn draw_at(e: &mut Editor, tool: Tool, position: DVec3, size: DVec3) {
    e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.position = position;
    p.size = size;
    if let Some(r) = p.radial.as_mut() {
        r.radius = size * 0.5;
    }
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

/// TPN-07: a picked primitive starts from the size and position it
/// finished with last time, each tool its own, so Apply makes the same
/// one in the same spot.
#[test]
fn apply_repeats_the_last_one_of_that_tool_where_it_was() {
    let (spot, size) = (DVec3::new(4., 0., 0.), DVec3::new(2., 1., 3.));
    for tool in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
        let mut e = editor();
        draw_at(&mut e, tool, spot, size);
        let first = e.scene.active().unwrap().mesh.clone();
        // Another tool's last place is its own.
        for other in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
            if other != tool {
                e.dispatch(Command::Activate(other)).unwrap();
                let p = &e.session.live.as_ref().unwrap().params;
                assert_eq!(p.position, DVec3::ZERO, "{tool:?} then {other:?}");
                e.dispatch(Command::Drop).unwrap();
            }
        }
        e.dispatch(Command::Activate(tool)).unwrap();
        let p = e.session.live.as_ref().unwrap().params.clone();
        assert_eq!((p.position, p.size), (spot, size), "{tool:?}");
        if let Some(r) = p.radial {
            assert_eq!(r.radius, size * 0.5, "{tool:?}");
        }
        assert_eq!(e.scene.active().unwrap().mesh, first, "picked: no change");
        e.dispatch(Command::Apply).unwrap();
        let mesh = &e.scene.active().unwrap().mesh;
        assert_eq!(mesh.faces.len(), 2 * first.faces.len(), "{tool:?}");
        // The copy sits on the first one: every point is one of its points.
        let twice = mesh.vertices.len();
        assert_eq!(twice, 2 * first.vertices.len(), "{tool:?}");
        for (new, old) in mesh.vertices[twice / 2..].iter().zip(&first.vertices) {
            assert!((*new - *old).length() < 1e-9, "{tool:?}: {new:?} {old:?}");
        }
    }
}

/// TPN-07: Reset Tool Attributes forgets the last place: the picked tool,
/// and the next pick, are back at the starting size at the origin.
#[test]
fn reset_puts_back_the_starting_size_at_the_origin() {
    for tool in [Tool::Box, Tool::Sphere, Tool::Cylinder] {
        let mut fresh = editor();
        fresh.dispatch(Command::Activate(tool)).unwrap();
        let start = fresh.session.live.as_ref().unwrap().params.clone();

        let mut e = editor();
        draw_at(&mut e, tool, DVec3::new(4., 0., 0.), DVec3::splat(3.));
        e.dispatch(Command::Activate(tool)).unwrap();
        e.dispatch(Command::ResetPrimitive).unwrap();
        for again in [false, true] {
            if again {
                e.dispatch(Command::Drop).unwrap();
                e.dispatch(Command::Activate(tool)).unwrap();
            }
            let p = &e.session.live.as_ref().unwrap().params;
            assert_eq!((p.position, p.size), (start.position, start.size));
            assert_eq!(
                p.radial.map(|r| r.radius),
                start.radial.map(|r| r.radius),
                "{tool:?}"
            );
        }
    }
}

/// A cancelled or never-drawn primitive doesn't change the last place.
#[test]
fn cancel_keeps_the_place_of_the_last_finished_one() {
    let mut e = editor();
    let (spot, size) = (DVec3::new(1., 2., 3.), DVec3::splat(2.));
    draw_at(&mut e, Tool::Box, spot, size);
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.position = DVec3::splat(9.);
    p.size = DVec3::splat(5.);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    let p = &e.session.live.as_ref().unwrap().params;
    assert_eq!((p.position, p.size), (spot, size));
}
