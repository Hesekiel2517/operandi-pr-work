//! #607: Fit (A) with nothing to frame frames a fixed 2 m box at the
//! origin (FE-01..04), and Shift+A with nothing selected does what A does
//! (FE-05).
use crate::camera::View;
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::item_list::AddItemKind;

const SIZE: Vec2 = vec2(1200., 800.);
/// How close two framings must agree.
const SAME: f64 = 1e-9;

/// A Perspective view turned to an odd angle, rolled too.
fn turn(a: &mut Operandi, view: View) {
    a.camera.view = view;
    a.camera.yaw = 0.7;
    a.camera.pitch = -0.4;
    a.camera.roll = 0.25;
    a.camera.target = DVec3::new(5., -3., 8.);
    a.camera.distance = 123.;
}

/// Where Fit puts the view for a visible 2 m box at the origin.
fn box_framing(view: View) -> (DVec3, f64) {
    let mut a = box_app();
    turn(&mut a, view);
    a.frame(false);
    (a.camera.target, a.camera.distance)
}

fn assert_origin_box(a: &Operandi, view: View) {
    let (target, distance) = box_framing(view);
    assert!(
        a.camera.target.distance(target) < SAME,
        "{} vs {target}",
        a.camera.target
    );
    assert!(
        (a.camera.distance - distance).abs() < SAME,
        "{} vs {distance}",
        a.camera.distance
    );
    // FE-03: only centre and zoom change.
    assert_eq!(
        (a.camera.yaw, a.camera.pitch, a.camera.roll),
        (0.7, -0.4, 0.25)
    );
}

#[test]
fn fit_in_an_empty_scene_frames_the_origin_box() {
    for view in [View::Perspective, View::Top] {
        let mut a = Operandi::empty();
        turn(&mut a, view);
        a.frame(false);
        assert_origin_box(&a, view);
        // FE-04: again, no drift.
        a.frame(false);
        assert_origin_box(&a, view);
    }
}

#[test]
fn fit_ignores_cameras_lights_and_hidden_meshes() {
    let mut a = box_app();
    a.run(Command::AddItem(AddItemKind::Camera));
    a.run(Command::AddItem(AddItemKind::Light(Default::default())));
    for item in a.editor.scene.items.iter_mut() {
        item.transform.translation += DVec3::new(4., 2., 3.);
        if !item.mesh.vertices.is_empty() {
            item.visible = false;
        }
    }
    turn(&mut a, View::Perspective);
    a.frame(false);
    assert_origin_box(&a, View::Perspective);
}

#[test]
fn shift_a_with_nothing_selected_fits_everything() {
    // A 2 m box moved to x = 6, nothing selected: Shift+A frames it as A does.
    let mut a = box_app();
    let id = a.editor.scene.selection.item.unwrap();
    a.editor.scene.item_mut(id).unwrap().transform.translation = DVec3::new(6., 0., 0.);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces.clear();
    turn(&mut a, View::Perspective);
    shift_a(&mut a);
    assert!(
        a.camera.target.distance(DVec3::new(6., 0., 0.)) < 1e-6,
        "{}: {}",
        a.camera.target,
        a.status
    );
    // And in an empty scene, the origin box.
    let mut a = Operandi::empty();
    turn(&mut a, View::Perspective);
    a.frame(true);
    assert_origin_box(&a, View::Perspective);
}

fn shift_a(a: &mut Operandi) {
    let ctx = Context::default();
    draw(a, &ctx, SIZE, vec![Event::PointerMoved(pos2(600., 400.))]);
    for pressed in [true, false] {
        draw(
            a,
            &ctx,
            SIZE,
            vec![Event::Key {
                key: Key::A,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::SHIFT,
            }],
        );
    }
}
