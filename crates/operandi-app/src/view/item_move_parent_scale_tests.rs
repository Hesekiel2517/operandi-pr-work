//! GitHub #917: under the default Action Center a lone child takes Move in
//! its channels, in its parent's space. Dragged along an arrow it stays
//! under the pointer however its parents are scaled, turned or leaning.
use crate::*;
use glam::dvec3;

const SIZE: Vec2 = vec2(1440., 900.);
/// How far each drag carries the item along its arrow, metres.
const DRAG: f64 = 1.;

/// A quad under a group turned and scaled ×2, under a group that halves Z:
/// the inner group's axes lean in the world. Item mode, the quad selected,
/// Move live under the default Action Center.
fn rig() -> (Operandi, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let quad = a.editor.scene.active().unwrap().id;
    let scene = &mut a.editor.scene;
    let outer = scene.add_group_locator().unwrap();
    scene.item_mut(outer).unwrap().transform.scale = dvec3(1., 1., 0.5);
    let inner = scene.add_group_locator().unwrap();
    let t = &mut scene.item_mut(inner).unwrap().transform;
    t.rotation = dvec3(0.5, 0.3, -0.2);
    t.scale = DVec3::splat(2.);
    t.translation = dvec3(1., 0., 0.);
    scene.set_parent(inner, Some(outer), false).unwrap();
    scene.set_parent(quad, Some(inner), false).unwrap();
    scene.item_mut(quad).unwrap().transform.translation = dvec3(0.3, 0.2, 0.1);
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItems(vec![quad]));
    a.camera.view = View::Perspective;
    a.camera.target = a.editor.scene.item_pivot(quad).unwrap();
    a.camera.distance = 12.;
    a.activate(Tool::Move);
    (a, quad)
}

fn pivot(a: &Operandi, id: u64) -> DVec3 {
    a.editor.scene.item_pivot(id).unwrap()
}

/// A drag of the `axis` arrow from the handle to `DRAG` metres along it.
fn drag_arrow(a: &mut Operandi, axis: usize) {
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    let center = a.transform_handle_center();
    let arrow = a.handle_axis(axis);
    let start = a.camera.project(center, r).unwrap().0;
    let end = a.camera.project(center + arrow * DRAG, r).unwrap().0;
    let params = a.editor.session.live.as_ref().unwrap().params.clone();
    a.handle_origin.set(Some(center));
    a.update_handle(axis, params, start, end, Tool::Move, r);
}

#[test]
fn a_child_of_a_scaled_leaning_parent_stays_under_the_dragged_arrow() {
    for axis in 0..3 {
        let (mut a, quad) = rig();
        let parent_axes = a.editor.handle_channel_axes().expect("channel axes");
        let arrow = a.handle_axis(axis);
        // The arrow points along the parent's real axis, not a squared-up one.
        let real = parent_axes.col(axis).normalize();
        assert!(
            arrow.distance(real) < 1e-9,
            "axis {axis}: {arrow} != {real}"
        );
        let before = pivot(&a, quad);
        drag_arrow(&mut a, axis);
        let moved = pivot(&a, quad) - before;
        // Screen positions are 32-bit: a few tenths of a millimetre.
        assert!(
            moved.distance(arrow * DRAG) < 2e-3,
            "axis {axis}: moved {moved}, the pointer went {}",
            arrow * DRAG
        );
        // The handle rides with the item, so the next frame of the drag
        // measures from where the item is.
        let handle = a.transform_handle_center();
        assert!(
            handle.distance(pivot(&a, quad)) < 1e-9,
            "axis {axis}: the handle at {handle} left the item at {}",
            pivot(&a, quad)
        );
        // The value is the channel amount: the world distance over the
        // parent axis's length.
        let delta = a.editor.session.live.as_ref().unwrap().params.delta;
        let want = DRAG / parent_axes.col(axis).length();
        assert!((delta[axis] - want).abs() < 2e-3, "axis {axis}: {delta}");
    }
}

#[test]
fn a_typed_move_stays_a_channel_amount_under_a_scaled_parent() {
    let (mut a, quad) = rig();
    let before = a.editor.scene.item(quad).unwrap().transform.translation;
    let mut params = a.editor.session.live.as_ref().unwrap().params.clone();
    params.delta = dvec3(0.25, 0., 0.);
    a.editor.dispatch(Command::Preview(params)).unwrap();
    let after = a.editor.scene.item(quad).unwrap().transform.translation;
    assert!(
        after.distance(before + dvec3(0.25, 0., 0.)) < 1e-12,
        "{after}"
    );
}

#[test]
fn an_unparented_item_keeps_its_world_arrows_and_drag() {
    let (mut a, quad) = rig();
    a.run(Command::Drop);
    a.editor.scene.set_parent(quad, None, true).unwrap();
    a.activate(Tool::Move);
    assert_eq!(a.editor.handle_channel_axes(), None);
    let before = pivot(&a, quad);
    drag_arrow(&mut a, 0);
    let moved = pivot(&a, quad) - before;
    assert!(moved.distance(DVec3::X * DRAG) < 2e-3, "{moved}");
}
