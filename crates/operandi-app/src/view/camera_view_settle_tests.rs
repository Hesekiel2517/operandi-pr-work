//! Camera view navigation without a press (wheel, trackpad, 3D mouse):
//! the camera item moves once the view holds still, as one undo step, and
//! moving a camera keeps the picking surface. Writing the camera every
//! frame made Camera view navigation crawl on heavy scenes.
use crate::camera_light_ui::SETTLE;
use crate::*;
use operandi_core::camera_light::item_frame;

fn rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))
}

/// A new document (it has a render camera) looking through its camera.
fn app() -> (Operandi, u64) {
    let mut a = Operandi::empty();
    a.initialize_new_document();
    let id = a.editor.scene.render_camera().unwrap();
    a.enter_camera_view();
    a.sync_camera_view(rect());
    (a, id)
}

fn camera_position(a: &Operandi, id: u64) -> DVec3 {
    item_frame(&a.editor.scene, id).unwrap().position
}

/// One wheel-zoom frame: the view moves, nothing is held.
fn wheel_frame(a: &mut Operandi) {
    a.camera.distance *= 0.9;
    a.sync_camera_view(rect());
}

/// Let the waiting move's quiet time pass.
fn wait_out(a: &mut Operandi) {
    let (p, _) = a.camera.settling.expect("a move waits");
    a.camera.settling = Some((p, std::time::Instant::now() - SETTLE));
}

#[test]
fn a_wheel_gesture_moves_the_camera_once_it_holds_still() {
    let (mut a, id) = app();
    let before = camera_position(&a, id);
    let undo = a.editor.history.undo.len();
    for _ in 0..5 {
        wheel_frame(&mut a);
    }
    // Still moving (and then just stopped): nothing written yet, and a
    // repaint is asked for so the write happens even if the app idles.
    assert_eq!(camera_position(&a, id), before);
    assert_eq!(a.editor.history.undo.len(), undo);
    a.sync_camera_view(rect());
    assert_eq!(a.editor.history.undo.len(), undo);
    assert!(a.camera_view_settle_in().is_some());
    let (eye, ..) = a.camera.basis();
    wait_out(&mut a);
    a.sync_camera_view(rect());
    assert_eq!(
        a.editor.history.undo.len(),
        undo + 1,
        "one step for the gesture"
    );
    assert!((camera_position(&a, id) - eye).length() < 1e-9);
    assert!(a.camera.settling.is_none() && a.camera_view_settle_in().is_none());
    // The view stays put after the write, and later frames write nothing.
    let (eye2, ..) = a.camera.basis();
    assert!((eye2 - eye).length() < 1e-6);
    a.sync_camera_view(rect());
    assert_eq!(a.editor.history.undo.len(), undo + 1);
}

#[test]
fn a_drag_still_moves_the_camera_on_release_without_waiting() {
    let (mut a, id) = app();
    let undo = a.editor.history.undo.len();
    a.pointer_held = true;
    for _ in 0..3 {
        a.camera.yaw += 0.1;
        a.sync_camera_view(rect());
    }
    assert_eq!(a.editor.history.undo.len(), undo);
    assert!(
        a.camera_view_settle_in().is_none(),
        "no repaints while held"
    );
    let (eye, ..) = a.camera.basis();
    a.pointer_held = false;
    a.sync_camera_view(rect());
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    assert!((camera_position(&a, id) - eye).length() < 1e-9);
}

#[test]
fn undo_during_the_wait_undoes_the_waiting_move() {
    let (mut a, id) = app();
    let before = camera_position(&a, id);
    let undo = a.editor.history.undo.len();
    wheel_frame(&mut a);
    wheel_frame(&mut a);
    // Undo straight away: the move is written first, then undone, so the
    // camera and the view are back where they were and Redo brings it.
    a.run(Command::Undo);
    assert_eq!(a.editor.history.undo.len(), undo);
    assert!((camera_position(&a, id) - before).length() < 1e-9);
    a.sync_camera_view(rect());
    let (eye, ..) = a.camera.basis();
    assert!((eye - before).length() < 1e-9);
    a.run(Command::Redo);
    assert_ne!(camera_position(&a, id), before);
}

#[test]
fn leaving_camera_view_keeps_a_waiting_move() {
    let (mut a, id) = app();
    let before = camera_position(&a, id);
    wheel_frame(&mut a);
    let (eye, ..) = a.camera.basis();
    a.leave_camera_view();
    assert_ne!(camera_position(&a, id), before);
    assert!((camera_position(&a, id) - eye).length() < 1e-9);
}

#[test]
fn moving_a_camera_keeps_the_picking_surface() {
    let (mut a, id) = app();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::primitive::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.pick_surface();
    let builds = a.surface_cache.builds();
    wheel_frame(&mut a);
    wait_out(&mut a);
    a.sync_camera_view(rect());
    assert!(camera_position(&a, id).is_finite());
    a.pick_surface();
    assert_eq!(
        a.surface_cache.builds(),
        builds,
        "a camera move rebuilt picking"
    );
    // A mesh under the camera moves with it: then picking does rebuild.
    let mesh = a.editor.scene.active().unwrap().id;
    a.editor
        .scene
        .items
        .iter_mut()
        .find(|i| i.id == mesh)
        .unwrap()
        .parent = Some(id);
    a.pick_surface();
    let builds = a.surface_cache.builds();
    wheel_frame(&mut a);
    wait_out(&mut a);
    a.sync_camera_view(rect());
    a.pick_surface();
    assert_eq!(a.surface_cache.builds(), builds + 1);
}

/// Opening a file while looking through a camera shows the file's camera
/// where it was saved. Framing on open used to move it and mark the scene
/// changed.
#[test]
fn opening_a_scene_in_camera_view_leaves_its_camera_alone() {
    let (mut a, id) = app();
    a.viewport_rect = rect();
    let mut saved = a.editor.scene.clone();
    let camera = saved.items.iter_mut().find(|i| i.id == id).unwrap();
    camera.transform.translation = DVec3::new(4., 3., 7.5);
    let expected = item_frame(&saved, id).unwrap().position;
    a.open_loaded("/tmp/camera-view.opscene".into(), saved);
    for _ in 0..3 {
        a.sync_camera_view(rect());
    }
    assert!(a.camera.through, "still looking through the camera");
    assert_eq!(camera_position(&a, id), expected);
    assert!(
        a.editor.history.undo.is_empty(),
        "opening changed the scene"
    );
    let (eye, ..) = a.camera.basis();
    assert!(
        (eye - expected).length() < 1e-6,
        "the view shows that camera"
    );
}

/// The same for Light view, whose light followed the framed view.
#[test]
fn opening_a_scene_in_light_view_leaves_its_light_alone() {
    let (mut a, _) = app();
    a.viewport_rect = rect();
    let light = a.editor.scene.items.iter().find(|i| i.light.is_some());
    let light = light.unwrap().id;
    a.enter_light_view(Some(light));
    a.sync_camera_view(rect());
    let saved = a.editor.scene.clone();
    let expected = item_frame(&saved, light).unwrap().position;
    a.open_loaded("/tmp/light-view.opscene".into(), saved);
    a.sync_camera_view(rect());
    if a.camera.settling.is_some() {
        wait_out(&mut a);
    }
    a.sync_camera_view(rect());
    assert_eq!(
        item_frame(&a.editor.scene, light).unwrap().position,
        expected
    );
    assert!(
        a.editor.history.undo.is_empty(),
        "opening changed the scene"
    );
}

/// Runs a typed command.
fn run(a: &mut Operandi, line: &str) {
    let done = operandi_core::command_line::run_line(&mut a.editor, line);
    done.expect("headless")
        .unwrap_or_else(|e| panic!("{line}: {e}"));
}

/// A mesh whose X drives `channel` of `item`.
fn driver(a: &mut Operandi, item: u64, channel: &str) -> u64 {
    a.editor.scene.new_mesh().unwrap();
    let lead = a.editor.scene.items.last().unwrap().id;
    let output = format!("{item}:{channel}");
    run(
        a,
        &format!(
            "operandi.rig.modifierAdd kind:expression item:0 expr:{{lead}} inputs:lead={lead}:pos.X output:{output}"
        ),
    );
    lead
}

fn set_x(a: &mut Operandi, item: u64, x: f64) {
    run(
        a,
        &format!("operandi.channel.setValues channels:{{{item}:pos.X}} values:{x}"),
    );
}

#[test]
fn camera_view_follows_a_camera_the_rig_moves() {
    let (mut a, id) = app();
    let lead = driver(&mut a, id, "pos.X");
    let lens = driver(&mut a, id, "focalLength");
    set_x(&mut a, lens, 0.05);
    a.sync_camera_view(rect());
    let wide = a.camera.lens;
    for x in [3., -2.] {
        set_x(&mut a, lead, x);
        a.sync_camera_view(rect());
        assert!((a.camera.basis().0.x - x).abs() < 1e-6, "{x}");
    }
    set_x(&mut a, lens, 0.1);
    a.sync_camera_view(rect());
    assert!((a.camera.lens / wide - 2.).abs() < 1e-3);
}

#[test]
fn navigating_does_not_move_a_camera_its_rig_places() {
    let (mut a, id) = app();
    let lead = driver(&mut a, id, "pos.X");
    set_x(&mut a, lead, 3.);
    a.sync_camera_view(rect());
    let (undo, seen) = (a.editor.history.undo.len(), a.camera.basis().0);
    wheel_frame(&mut a);
    wait_out(&mut a);
    a.sync_camera_view(rect());
    assert_eq!(a.editor.history.undo.len(), undo);
    assert!(a.status.contains("placed by its rig"), "{}", a.status);
    assert!(
        (a.camera.basis().0 - seen).length() < 1e-6,
        "back at the camera"
    );
}

#[test]
fn navigating_moves_a_camera_under_a_parent_its_rig_moves() {
    let (mut a, id) = app();
    a.editor.scene.new_mesh().unwrap();
    let crane = a.editor.scene.items.last().unwrap().id;
    let lead = driver(&mut a, crane, "pos.X");
    a.editor.scene.item_mut(id).unwrap().parent = Some(crane);
    set_x(&mut a, lead, 4.);
    a.sync_camera_view(rect());
    let undo = a.editor.history.undo.len();
    wheel_frame(&mut a);
    let eye = a.camera.basis().0;
    wait_out(&mut a);
    a.sync_camera_view(rect());
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    assert!((a.camera.basis().0 - eye).length() < 1e-6, "the view stays");
}
