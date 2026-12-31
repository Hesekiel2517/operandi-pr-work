use super::*;
use crate::tests::box_app;

/// The box seen from the front with its near polygon in a region that selects a second mesh and starts Rotate.
fn region_app() -> (Operandi, u64, u64, Pos2, Rect) {
    let mut a = box_app();
    a.camera.view = crate::camera::View::Front;
    let mesh = a.editor.scene.items[0].id;
    a.editor.scene.new_mesh().unwrap();
    let other = a.editor.scene.selection.item.unwrap();
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(Some(mesh)));
    let r = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
    // Off the middle, where the camera's glyph and the handles are.
    let at = a.camera.project(DVec3::new(0.5, 0.4, 1.), r).unwrap().0;
    let (id, face, _) = a.pick_face(at, r).unwrap();
    assert_eq!(id, mesh);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![face].into();
    a.execute(&format!("poly.pcrAssign Hand selItem:{other} cmd:Rotate"));
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(Some(mesh)));
    assert_eq!(a.glyph_at(at, r), None);
    assert!(!a.on_a_tool_handle(at, r));
    (a, mesh, other, at, r)
}

fn live(a: &Operandi) -> Option<Tool> {
    a.editor.session.live.as_ref().map(|l| l.tool)
}

fn marks(a: &Operandi, at: Option<Pos2>, r: Rect) -> Option<(StripMarks, bool)> {
    let scene = &a.editor.scene;
    let _ = a.surface_cache.get(scene, &a.subdivision_cache);
    a.command_region_marks(scene, at, r)
}

#[test]
fn a_press_selects_the_item_then_runs_the_command() {
    let (mut a, _, other, at, r) = region_app();
    assert!(a.command_region_press(at, r, Modifiers::NONE));
    assert_eq!(a.editor.scene.selected_items(), vec![other]);
    assert_eq!(live(&a), Some(Tool::Rotate), "{}", a.status);
}

/// CTL-11: with Move on the region answers too, and Move is off afterwards.
#[test]
fn a_press_with_move_on_drops_move() {
    let (mut a, _, other, at, r) = region_app();
    let mesh = a.editor.scene.selection.item.unwrap();
    let item = a.editor.scene.item_mut(mesh).unwrap();
    item.common.command_regions[0].command.clear();
    a.activate(Tool::Move);
    assert!(a.command_region_press(at, r, Modifiers::NONE));
    assert_eq!(a.editor.scene.selected_items(), vec![other]);
    assert_eq!(live(&a), None);
}

#[test]
fn only_a_plain_press_on_a_region_in_items_mode_counts() {
    let (mut a, mesh, _, at, r) = region_app();
    assert!(!a.command_region_press(at, r, Modifiers::SHIFT));
    assert!(!a.command_region_press(r.min, r, Modifiers::NONE));
    a.execute("cmdRegions.disable true");
    assert!(!a.command_region_press(at, r, Modifiers::NONE));
    assert!(marks(&a, Some(at), r).is_none());
    a.execute("cmdRegions.disable false");
    a.run(Command::Mode(Mode::Polygon));
    assert!(!a.command_region_press(at, r, Modifiers::NONE));
    assert_eq!(a.editor.scene.selected_items(), vec![mesh]);
    assert_eq!(live(&a), None);
}

#[test]
fn with_the_tool_switch_off_the_ordinary_click_follows() {
    let (mut a, _, other, at, r) = region_app();
    a.execute("gesture.enable false");
    assert!(!a.command_region_press(at, r, Modifiers::NONE));
    assert_eq!(a.editor.scene.selected_items(), vec![other]);
}

/// A scene from someone else can hold any line; a click must not run it.
#[test]
fn a_press_never_runs_a_file_command_from_a_scene() {
    let (mut a, mesh, _, at, r) = region_app();
    let item = a.editor.scene.item_mut(mesh).unwrap();
    item.common.command_regions[0].command = "scene.save".into();
    assert!(a.command_region_press(at, r, Modifiers::NONE));
    assert!(a.status.contains("can't run"), "{}", a.status);
}

#[test]
fn a_region_lights_up_under_the_pointer_and_always_in_polygons_mode() {
    let (mut a, mesh, _, at, r) = region_app();
    assert!(marks(&a, None, r).is_none());
    let (lit, whole) = marks(&a, Some(at), r).unwrap();
    assert!(whole);
    assert_eq!(lit.faces(mesh).unwrap().len(), 1);
    a.run(Command::Mode(Mode::Polygon));
    let (away, whole) = marks(&a, None, r).unwrap();
    assert!(!whole);
    let color = |m: &StripMarks| *m.faces(mesh).unwrap().values().next().unwrap();
    let (over, _) = marks(&a, Some(at), r).unwrap();
    assert_ne!(color(&over), color(&away), "paler under the pointer");
}
