//! The view menu's Camera sub-menu (#1011): (Current Selection), (Render
//! Camera) and every camera by name.
use crate::view::camera_view_menu::CameraPick;
use crate::*;
use operandi_core::item_list::AddItemKind;

fn app() -> Operandi {
    let mut a = Operandi::empty();
    a.initialize_new_document();
    a
}

/// Add a camera, selected; returns its id.
fn add_camera(a: &mut Operandi) -> u64 {
    a.add_item(AddItemKind::Camera);
    a.editor.scene.selection.item.unwrap()
}

/// Two cameras besides the new scene's own, the second selected.
fn three_cameras() -> (Operandi, [u64; 3]) {
    let mut a = app();
    let first = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.camera.is_some())
        .map(|i| i.id)
        .expect("a new scene has a camera");
    let second = add_camera(&mut a);
    let third = add_camera(&mut a);
    (a, [first, second, third])
}

#[test]
fn a_camera_by_name_stays_on_that_camera() {
    let (mut a, [first, _, third]) = three_cameras();
    a.pick_camera_view(CameraPick::Item(first));
    assert!(a.camera.through && !a.camera.through_render);
    assert_eq!(a.through_camera(), Some(first));
    // Selecting another camera doesn't change what the view shows.
    a.editor.scene.selection.item = Some(third);
    assert_eq!(a.through_camera(), Some(first));
}

#[test]
fn current_selection_follows_the_selected_camera() {
    let (mut a, [first, second, _]) = three_cameras();
    a.editor.scene.selection.item = Some(second);
    a.pick_camera_view(CameraPick::Selection);
    assert!(a.camera.through);
    assert_eq!(a.camera.through_item, None);
    assert_eq!(a.through_camera(), Some(second));
    a.editor.scene.selection.item = Some(first);
    assert_eq!(a.through_camera(), Some(first));
}

#[test]
fn current_selection_needs_a_selected_camera() {
    let (mut a, _) = three_cameras();
    a.editor.scene.selection.item = None;
    a.pick_camera_view(CameraPick::Selection);
    assert!(!a.camera.through);
    assert_eq!(a.status, "Select a camera to look through");
}

#[test]
fn render_camera_follows_the_scene_render_camera() {
    let (mut a, [first, second, third]) = three_cameras();
    a.editor.scene.set_render_camera(second).unwrap();
    a.editor.scene.selection.item = Some(third);
    a.pick_camera_view(CameraPick::Render);
    assert!(a.camera.through && a.camera.through_render);
    assert_eq!(a.through_camera(), Some(second));
    assert!(
        a.view_title().ends_with("Render Camera"),
        "{}",
        a.view_title()
    );
    // Another camera becomes the render camera: the view follows it.
    a.editor.scene.set_render_camera(first).unwrap();
    assert_eq!(a.through_camera(), Some(first));
}

#[test]
fn render_camera_with_no_camera_leaves_the_view() {
    let mut a = app();
    a.editor.scene.items.retain(|i| i.camera.is_none());
    a.pick_camera_view(CameraPick::Render);
    assert!(!a.camera.through);
    assert_eq!(a.status, "The scene has no render camera");
}

#[test]
fn picking_another_entry_or_leaving_drops_render_camera() {
    let (mut a, [first, ..]) = three_cameras();
    a.pick_camera_view(CameraPick::Render);
    a.pick_camera_view(CameraPick::Item(first));
    assert!(!a.camera.through_render);
    assert_eq!(a.through_camera(), Some(first));
    a.pick_camera_view(CameraPick::Render);
    a.choose_view_type(Some(crate::camera::View::Top));
    assert!(!a.camera.through && !a.camera.through_render);
    // Numpad "." / the old single entry: the selected camera again.
    a.pick_camera_view(CameraPick::Render);
    a.leave_camera_view();
    a.enter_camera_view();
    assert!(!a.camera.through_render);
}

#[test]
fn a_camera_from_light_view_puts_back_the_own_view_on_leaving() {
    let (mut a, [first, ..]) = three_cameras();
    let before = a.camera.pose();
    a.add_item(AddItemKind::Light(
        operandi_core::camera_light::LightKind::Spot,
    ));
    let light = a.editor.scene.selection.item.unwrap();
    a.enter_light_view(Some(light));
    a.pick_camera_view(CameraPick::Item(first));
    assert!(a.camera.light.is_none() && a.camera.through);
    assert_eq!(a.through_camera(), Some(first));
    a.leave_camera_view();
    assert_eq!(a.camera.pose(), before);
}
