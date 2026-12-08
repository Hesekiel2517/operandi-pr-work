//! Numpad "." Perspective View, SC-054 "Perspective (press again:
//! camera)": Perspective, then the scene's camera, then back.
use crate::tests::box_app;
use crate::*;

#[test]
fn press_again_goes_to_the_camera_and_back() {
    let mut a = box_app();
    a.add_item(operandi_core::item_list::AddItemKind::Camera);
    a.camera.view = View::Top;
    a.execute("perspective view");
    assert_eq!(a.camera.view, View::Perspective);
    assert!(!a.camera.looks_through());
    a.execute("perspective view");
    assert!(a.camera.through, "second press: Camera view");
    a.execute("perspective view");
    assert!(
        !a.camera.looks_through(),
        "third press: back to Perspective"
    );
    assert_eq!(a.camera.view, View::Perspective);
}

#[test]
fn no_camera_stays_perspective_and_says_why() {
    let mut a = box_app();
    a.camera.view = View::Perspective;
    a.execute("perspective view");
    assert_eq!(a.camera.view, View::Perspective);
    assert!(!a.camera.looks_through());
    assert!(a.status.contains("no camera"), "{}", a.status);
}

/// Forum report 2026-12-02: "." into Camera view and "." again came back
/// to Perspective where the camera was, losing the view's own placement.
#[test]
fn back_from_the_camera_is_where_perspective_was() {
    let mut a = box_app();
    a.add_item(operandi_core::item_list::AddItemKind::Camera);
    a.camera.view = View::Perspective;
    a.camera.target = glam::DVec3::new(1.5, -0.25, 2.);
    a.camera.distance = 7.5;
    a.camera.yaw = 2.25;
    a.camera.pitch = -0.5;
    a.camera.lens = 1.75;
    let before = a.camera.pose();
    a.execute("perspective view");
    assert!(a.camera.through);
    // The view takes the camera's placement for a frame, then leaves.
    let r = eframe::egui::Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::vec2(1600., 900.),
    );
    a.sync_camera_view(r);
    assert_ne!(a.camera.pose(), before, "Camera view moved the view");
    a.execute("perspective view");
    assert!(!a.camera.looks_through());
    assert_eq!(a.camera.pose(), before);
    assert_eq!(a.camera.own_view, None);
}

/// Camera view, then Light view, then out: the placement from before the
/// first one comes back, not the camera's.
#[test]
fn camera_then_light_view_still_returns_to_the_own_view() {
    let mut a = box_app();
    a.add_item(operandi_core::item_list::AddItemKind::Camera);
    let camera = a.editor.scene.selection.item.unwrap();
    a.add_item(operandi_core::item_list::AddItemKind::Light(
        operandi_core::camera_light::LightKind::Spot,
    ));
    let light = a.editor.scene.selection.item.unwrap();
    a.camera.target = glam::DVec3::new(-2., 1., 0.5);
    a.camera.distance = 3.25;
    let before = a.camera.pose();
    let r = eframe::egui::Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::vec2(1600., 900.),
    );
    a.look_through(camera).unwrap();
    a.sync_camera_view(r);
    a.look_through(light).unwrap();
    a.sync_camera_view(r);
    a.leave_camera_view();
    assert_eq!(a.camera.pose(), before);
}

/// FK-2: Shift+A in Camera view moves the camera item, its turn unchanged,
/// so the selection sits in the middle of the picture, and focuses the
/// camera there; one undo step puts it all back.
#[test]
fn frame_selection_in_camera_view_moves_and_focuses_the_camera() {
    let mut a = box_app();
    let mesh = a.editor.scene.items[0].id;
    a.add_item(operandi_core::item_list::AddItemKind::Camera);
    let camera = a.editor.scene.selection.item.unwrap();
    let r = eframe::egui::Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::vec2(1600., 900.),
    );
    a.viewport_rect = r;
    a.look_through(camera).unwrap();
    a.sync_camera_view(r);
    let before = a.editor.scene.item(camera).unwrap().clone();
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(Some(mesh)));
    let centre = crate::orbit_selected::selection_centre(&a.editor.scene).unwrap();
    let undo = a.editor.history.undo.len();
    a.execute("frame selection");
    a.sync_camera_view(r);
    let after = a.editor.scene.item(camera).unwrap();
    assert_eq!(
        after.transform.rotation, before.transform.rotation,
        "no aiming"
    );
    assert_ne!(after.transform.translation, before.transform.translation);
    let (at, _) = a.camera.project(centre, r).unwrap();
    assert!(at.distance(r.center()) < 0.5, "{at:?}");
    let settings = after.camera.as_ref().unwrap();
    let eye = a.camera.basis().0;
    assert!((settings.focus_distance - eye.distance(centre)).abs() < 1e-6);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.item(camera).unwrap(), &before);
}
