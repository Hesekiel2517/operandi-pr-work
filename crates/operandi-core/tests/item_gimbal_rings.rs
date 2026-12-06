//! GitHub #610: in Item mode under the default Action Center the Rotate
//! rings are the item's gimbal (spec item-rotate-scale IRS-02..IRS-12):
//! one ring per rotation channel, each about the axis that channel turns
//! the item about right now. The numbers are the spec's measured cases.
use glam::{DMat3, DVec3, dvec3};
use operandi_core::item_pivots::gimbal_axes;
use operandi_core::*;

const TOLERANCE: f64 = 5e-5;

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < TOLERANCE
}
fn degrees(x: f64, y: f64, z: f64) -> DVec3 {
    dvec3(x, y, z).map(f64::to_radians)
}
fn new_item(e: &mut Editor, at: DVec3, turned: DVec3, order: RotationOrder) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    let item = e.scene.item_mut(id).unwrap();
    item.transform.translation = at;
    item.transform.rotation = turned;
    item.transform.set_rotation_order(order);
    id
}

/// The spec's scene S: a parent turned 45° about Y with a child at its
/// (1, 0.5, 0) turned `turned` in `order`. Item mode, the child selected.
fn scene_s(turned: DVec3, order: RotationOrder) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let parent = new_item(
        &mut e,
        DVec3::ZERO,
        degrees(0., 45., 0.),
        RotationOrder::Zxy,
    );
    let child = new_item(&mut e, dvec3(1., 0.5, 0.), turned, order);
    e.scene.set_parent(child, Some(parent), false).unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItems(vec![child])).unwrap();
    (e, parent, child)
}
fn assert_axes(got: DMat3, want: [DVec3; 3]) {
    for (i, want) in want.into_iter().enumerate() {
        assert!(
            near(got.col(i), want),
            "ring {i}: {} not {want}",
            got.col(i)
        );
    }
}

#[test]
fn an_unturned_childs_rings_are_its_parents_axes() {
    // IRS-03.
    let (e, _, child) = scene_s(DVec3::ZERO, RotationOrder::Zxy);
    assert_axes(
        gimbal_axes(&e.scene, child, DVec3::ZERO).unwrap(),
        [
            dvec3(0.7071, 0., -0.7071),
            DVec3::Y,
            dvec3(0.7071, 0., 0.7071),
        ],
    );
}

#[test]
fn a_turned_childs_rings_follow_its_rotation_order() {
    // IRS-04: ZXY. Y is the parent's, X is carried by Y, Z is the child's
    // own.
    let (e, _, child) = scene_s(degrees(30., 40., 50.), RotationOrder::Zxy);
    assert_axes(
        gimbal_axes(&e.scene, child, DVec3::ZERO).unwrap(),
        [
            dvec3(0.0872, 0., -0.9962),
            DVec3::Y,
            dvec3(0.8627, -0.5, 0.0755),
        ],
    );
    // IRS-05: XYZ. Z is the parent's, Y is carried by Z, X is the child's
    // own.
    let (e, _, child) = scene_s(degrees(30., 40., 50.), RotationOrder::Xyz);
    let axes = gimbal_axes(&e.scene, child, DVec3::ZERO).unwrap();
    assert_axes(
        axes,
        [
            dvec3(-0.1063, 0.5868, -0.8027),
            dvec3(-0.5417, 0.6428, 0.5417),
            dvec3(0.7071, 0., 0.7071),
        ],
    );
    let own_x = e.scene.world_matrix(child).unwrap().x_axis.truncate();
    assert!(near(axes.x_axis, own_x), "the innermost ring is the item's");
}

#[test]
fn an_item_without_a_parent_has_a_gimbal_on_the_world_axes() {
    // IRS-09.
    let mut e = Editor::default();
    let item = new_item(
        &mut e,
        DVec3::ZERO,
        degrees(30., 40., 50.),
        RotationOrder::Zxy,
    );
    assert_axes(
        gimbal_axes(&e.scene, item, DVec3::ZERO).unwrap(),
        [
            dvec3(0.7660, 0., -0.6428),
            DVec3::Y,
            dvec3(0.5567, -0.5, 0.6634),
        ],
    );
}

#[test]
fn a_parents_uneven_scale_does_not_lean_the_rings() {
    // IRS-11.
    let (mut e, parent, child) = scene_s(DVec3::ZERO, RotationOrder::Zxy);
    e.scene.item_mut(parent).unwrap().transform.scale = dvec3(2., 1., 1.);
    let axes = gimbal_axes(&e.scene, child, DVec3::ZERO).unwrap();
    assert_axes(
        axes,
        [
            dvec3(0.7071, 0., -0.7071),
            DVec3::Y,
            dvec3(0.7071, 0., 0.7071),
        ],
    );
}

#[test]
fn a_quarter_turn_on_the_middle_channel_lines_two_rings_up() {
    // IRS-12: gimbal lock is shown as it is.
    let (e, _, child) = scene_s(degrees(90., 40., 50.), RotationOrder::Zxy);
    let axes = gimbal_axes(&e.scene, child, DVec3::ZERO).unwrap();
    assert!(axes.z_axis.cross(axes.y_axis).length() < 1e-9);
}

#[test]
fn a_ring_turns_the_item_about_its_drawn_axis_through_one_channel() {
    // IRS-06 with IRS-02: each ring's angle goes into one channel, and
    // the item turns about that ring's axis, its pivot staying put.
    for order in RotationOrder::ALL {
        for ring in 0..3 {
            let (mut e, _, child) = scene_s(degrees(30., 40., 50.), order);
            e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
            let rings = e.item_ring_axes().expect("gimbal rings");
            let before = e.scene.world_matrix(child).unwrap();
            let mut delta = DVec3::ZERO;
            delta[ring] = 20.;
            let live = e.session.live.as_ref().unwrap().params.clone();
            e.dispatch(Command::Preview(Parameters { delta, ..live }))
                .unwrap();
            let mut want = degrees(30., 40., 50.);
            want[ring] += 20f64.to_radians();
            let item = e.scene.item(child).unwrap();
            assert!(near(item.transform.rotation, want), "{order:?} ring {ring}");
            assert_eq!(item.transform.translation, dvec3(1., 0.5, 0.));
            let turn = DMat3::from_axis_angle(rings.col(ring), 20f64.to_radians());
            let after = e.scene.world_matrix(child).unwrap();
            assert!(
                DMat3::from_mat4(after).abs_diff_eq(turn * DMat3::from_mat4(before), 1e-9),
                "{order:?} ring {ring} turns about its own axis"
            );
            assert!(near(after.w_axis.truncate(), before.w_axis.truncate()));
        }
    }
}

#[test]
fn the_rings_follow_the_item_while_the_tool_turns_it() {
    // The outermost ring never tilts; the others are carried by the
    // tool's angles so far (IRS-02 on the live values).
    let (mut e, _, _) = scene_s(degrees(30., 40., 50.), RotationOrder::Zxy);
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    let live = e.session.live.as_ref().unwrap().params.clone();
    e.dispatch(Command::Preview(Parameters {
        delta: dvec3(0., 20., 0.),
        ..live
    }))
    .unwrap();
    let rings = e.item_ring_axes().unwrap();
    assert!(near(rings.y_axis, DVec3::Y));
    // Ry(45 + 40 + 20) · X.
    assert!(near(rings.x_axis, dvec3(-0.2588, 0., -0.9659)));
}

#[test]
fn several_items_show_the_last_selected_items_gimbal() {
    // IRS-10: one handle, the primary item's rings; every selected item
    // takes the same angle on its own channel.
    let (mut e, parent, child) = scene_s(degrees(30., 40., 50.), RotationOrder::Zxy);
    let other = new_item(
        &mut e,
        dvec3(0., 0.5, 1.),
        degrees(10., 20., 30.),
        RotationOrder::Zxy,
    );
    e.scene.set_parent(other, Some(parent), false).unwrap();
    e.dispatch(Command::SelectItems(vec![child, other]))
        .unwrap();
    let primary = e.scene.selection.item.unwrap();
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    assert_eq!(
        e.item_ring_axes(),
        Some(gimbal_axes(&e.scene, primary, DVec3::ZERO).unwrap())
    );
    let live = e.session.live.as_ref().unwrap().params.clone();
    e.dispatch(Command::Preview(Parameters {
        delta: dvec3(20., 15., 0.),
        ..live
    }))
    .unwrap();
    let turned = |id: u64| e.scene.item(id).unwrap().transform.rotation;
    assert!(near(turned(child), degrees(50., 55., 50.)));
    assert!(near(turned(other), degrees(30., 35., 30.)));
}

#[test]
fn other_tools_modes_and_action_centers_have_no_gimbal() {
    let (mut e, _, _) = scene_s(degrees(30., 40., 50.), RotationOrder::Zxy);
    assert_eq!(e.item_ring_axes(), None, "no tool");
    for tool in [Tool::Move, Tool::Scale] {
        e.dispatch(Command::Activate(tool)).unwrap();
        assert_eq!(e.item_ring_axes(), None, "{tool:?}");
        e.dispatch(Command::Drop).unwrap();
    }
    e.dispatch(Command::Activate(Tool::Transform)).unwrap();
    assert!(e.item_ring_axes().is_some(), "Transform's rings (IRS-20)");
    e.dispatch(Command::Drop).unwrap();
    // An explicit Action Center turns the item about its frame in the
    // world: its rings stay the frame's (IRS-21).
    e.dispatch(Command::ActionContext(ActionContext::LOCAL))
        .unwrap();
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    assert_eq!(e.item_ring_axes(), None);
}
