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

fn project(a: &Operandi, p: DVec3, r: Rect) -> Pos2 {
    a.camera.project(p, r).unwrap().0
}

#[test]
fn transform_arrow_uses_a_fixed_origin_for_perspective_samples() {
    let (mut a, quad) = rig();
    a.activate(Tool::Transform);
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    let axis = 0;
    let arrow = a.handle_axis(axis);
    let before = pivot(&a, quad);
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    // Grab the arrow away from its origin, then sample the same drag at two distances.
    let grab = before + arrow * 0.5;
    let start = project(&a, grab, r);
    for distance in [DRAG, DRAG * 2.] {
        let end = project(&a, grab + arrow * distance, r);
        a.update_handle(axis, base.clone(), start, end, Tool::Transform, r);
        assert!(pivot(&a, quad).distance(before + arrow * distance) < 2e-3);
    }
}

#[test]
fn free_move_stays_at_the_pointer_across_preview_samples() {
    let (mut a, quad) = rig();
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    let before = pivot(&a, quad);
    let start = project(&a, before, r);
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    for offset in [vec2(70., 36.), vec2(-95., 62.)] {
        let end = start + offset;
        a.update_handle(
            viewport::FREE_HANDLE,
            base.clone(),
            start,
            end,
            Tool::Move,
            r,
        );
        assert!(project(&a, pivot(&a, quad), r).distance(end) < 0.01);
    }
}

#[test]
fn plane_circle_moves_in_its_two_leaning_arrows_across_samples() {
    use viewport::plane_handles::PLANE_HANDLE_BASE;

    let (mut a, quad) = rig();
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    let before = pivot(&a, quad);
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    let (x, y) = (a.handle_axis(0), a.handle_axis(1));
    let normal = x.cross(y).normalize();
    let grab = before + 0.6 * (x + y);
    let start = project(&a, grab, r);
    let id = PLANE_HANDLE_BASE + 2;
    for shift in [x * 1.4 + y * 0.6, x * 0.3 - y * 0.9] {
        let end = project(&a, grab + shift, r);
        a.update_handle(id, base.clone(), start, end, Tool::Move, r);
        let moved = pivot(&a, quad) - before;
        assert!(moved.distance(shift) < 2e-3, "{moved} != {shift}");
        assert!(moved.dot(normal).abs() < 1e-9);
        assert_eq!(
            a.editor.session.live.as_ref().unwrap().params.delta.z,
            base.delta.z
        );
    }
}

fn add_snap_target(a: &mut Operandi, child: u64, target: DVec3) {
    use crate::snapping::{SnappingPreferences, Targets};

    a.run(Command::Drop);
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: vec![target],
        ..Default::default()
    }
    .into();
    a.run(Command::SelectItems(vec![child]));
    a.snapping = SnappingPreferences {
        enabled: true,
        global: Targets {
            vertex: true,
            ..Targets::NONE
        },
        ..Default::default()
    };
    a.activate(Tool::Move);
}

#[test]
fn a_skewed_arrow_snaps_to_the_nearest_point_along_its_line() {
    let (mut a, quad) = rig();
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    let origin = pivot(&a, quad);
    let (x, y) = (a.handle_axis(0), a.handle_axis(1));
    let target = origin + x * DRAG + y * 0.5;
    add_snap_target(&mut a, quad, target);
    let start = project(&a, origin, r);
    let end = project(&a, target, r);
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    a.update_handle(0, base, start, end, Tool::Move, r);
    let expected = origin + x * (target - origin).dot(x);
    assert!(a.snap_marker.is_some());
    assert!(pivot(&a, quad).distance(expected) < 1e-9);
}

#[test]
fn snapping_a_plane_drag_keeps_the_third_position_channel_fixed() {
    use viewport::plane_handles::PLANE_HANDLE_BASE;

    let (mut a, quad) = rig();
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    let origin = pivot(&a, quad);
    let axes = a.editor.handle_channel_axes().unwrap();
    let normal = axes.x_axis.cross(axes.y_axis).normalize();
    let in_plane = origin + axes.x_axis * 0.3 + axes.y_axis * 0.2;
    add_snap_target(&mut a, quad, in_plane + normal * 0.01);
    let start = project(&a, origin, r);
    let end = project(&a, in_plane, r);
    let base = a.editor.session.live.as_ref().unwrap().params.clone();
    a.update_handle(PLANE_HANDLE_BASE + 2, base, start, end, Tool::Move, r);
    assert!(a.snap_marker.is_some());
    assert!(pivot(&a, quad).distance(in_plane) < 1e-9);
    assert_eq!(a.editor.session.live.as_ref().unwrap().params.delta.z, 0.);
}

#[test]
fn scale_keeps_its_square_handles_and_rotate_keeps_its_gimbal() {
    let (mut a, quad) = rig();
    a.run(Command::Drop);
    let parent = a.editor.scene.item(quad).unwrap().parent.unwrap();
    a.editor.scene.item_mut(parent).unwrap().transform.scale.z *= -1.;
    let world = a.editor.scene.world_matrix(parent).unwrap();
    let square = operandi_core::item_pivots::own_axes(world);
    a.activate(Tool::Scale);
    assert_eq!(a.editor.handle_channel_axes(), None);
    assert_eq!(a.editor.handle_frame().unwrap().basis, square);
    assert!((0..3).all(|axis| a.handle_axis(axis) == square.col(axis)));

    a.activate(Tool::Rotate);
    let rings = a.editor.item_ring_axes().unwrap();
    let handedness = a.handle_handedness();
    a.activate(Tool::Transform);
    assert!(a.editor.handle_frame().unwrap().basis.determinant() < 0.);
    assert_eq!(a.editor.item_ring_axes().unwrap(), rings);
    assert_eq!(a.handle_handedness(), handedness);
}

#[test]
fn a_scaled_parent_move_cancels_undoes_redoes_and_reopens() {
    let (mut a, quad) = rig();
    let before = pivot(&a, quad);
    drag_arrow(&mut a, 0);
    let preview = pivot(&a, quad);
    assert_ne!(preview, before);
    a.run(Command::Cancel);
    assert_eq!(pivot(&a, quad), before);

    a.activate(Tool::Move);
    drag_arrow(&mut a, 0);
    a.run(Command::Drop);
    assert_eq!(pivot(&a, quad), preview);
    a.run(Command::Undo);
    assert_eq!(pivot(&a, quad), before);
    a.run(Command::Redo);
    assert_eq!(pivot(&a, quad), preview);
    let bytes = persistence::encode(&a.editor.scene).unwrap();
    let reopened = persistence::decode(&bytes).unwrap();
    assert_eq!(reopened.item_pivot(quad).unwrap(), preview);
}

#[test]
fn nearly_coplanar_parent_axes_keep_the_finite_legacy_handle() {
    let (mut a, quad) = rig();
    a.run(Command::Drop);
    let parent = a.editor.scene.item(quad).unwrap().parent.unwrap();
    let outer = a.editor.scene.item(parent).unwrap().parent.unwrap();
    let root = a.editor.scene.add_group_locator().unwrap();
    // Stack two valid scales so the turned parent's axes are nearly coplanar.
    for group in [outer, root] {
        a.editor.scene.item_mut(group).unwrap().transform.scale.z = 1e-7;
    }
    a.editor.scene.set_parent(outer, Some(root), false).unwrap();
    a.run(Command::SelectItems(vec![quad]));
    assert!(a.run_ok(Command::Activate(Tool::Move)), "{}", a.status);
    assert_eq!(a.editor.handle_channel_axes(), None);
    assert!(a.editor.handle_frame().unwrap().basis.is_finite());
}
