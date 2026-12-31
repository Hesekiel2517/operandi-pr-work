//! Moving the view in the Preview's picture moves the camera it looks
//! through (RP-Q8), and the Preview follows that camera however it moves.
use super::preview_navigation::orbit_from;
use crate::camera_light_ui::SETTLE;
use crate::input::NavigationKind;
use crate::tests::draw;
use crate::*;
use glam::DQuat;
use operandi_core::camera_light::{item_frame, local_transform_for};

const SIZE: Vec2 = vec2(1000., 700.);

/// A new document (it has a render camera), its Preview open and asked to
/// render once, looked at through the camera in the 3D view.
fn app() -> (Operandi, u64, Context) {
    let mut a = Operandi::empty();
    a.initialize_new_document();
    a.preview
        .set_renderer(|_, _, _, _| Err("no picture in this test".into()));
    let id = a.editor.scene.render_camera().unwrap();
    a.enter_camera_view();
    let ctx = Context::default();
    a.open_preview();
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    a.restart_preview();
    a.poll_preview(&ctx);
    (a, id, ctx)
}

fn position(a: &Operandi, id: u64) -> DVec3 {
    item_frame(&a.editor.scene, id).unwrap().position
}

fn shown(a: &Operandi) -> operandi_cycles::View {
    a.preview_request().unwrap().view
}

/// Where the camera item looks from is where the Preview looks from.
fn assert_follows(a: &Operandi, id: u64, what: &str) {
    let (view, frame) = (shown(a), item_frame(&a.editor.scene, id).unwrap());
    assert!((view.position - frame.position).length() < 1e-9, "{what}");
    assert!((view.forward - frame.forward).length() < 1e-9, "{what}");
    assert!((view.up - frame.up).length() < 1e-9, "{what}");
}

#[test]
fn moving_the_view_in_the_preview_moves_its_camera_as_one_undo_step() {
    let (mut a, id, _) = app();
    let (before, undo) = (position(&a, id), a.editor.history.undo.len());
    for kind in [
        NavigationKind::Orbit,
        NavigationKind::Pan,
        NavigationKind::Zoom,
    ] {
        a.preview_navigate(kind, vec2(40., 10.), 400.);
    }
    // The picture shows the move at once; the camera gets it at the end.
    let moving = shown(&a);
    assert!((moving.position - before).length() > 1e-3);
    assert_eq!(position(&a, id), before);
    a.flush_preview_view();
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    assert!((position(&a, id) - moving.position).length() < 1e-9);
    assert_follows(&a, id, "after the move");
    a.run(Command::Undo);
    assert!((position(&a, id) - before).length() < 1e-9);
    assert_follows(&a, id, "after Undo");
    a.run(Command::Redo);
    assert_follows(&a, id, "after Redo");
    assert!((position(&a, id) - moving.position).length() < 1e-9);
}

#[test]
fn the_preview_keeps_following_the_camera_after_being_navigated() {
    let (mut a, id, ctx) = app();
    a.preview_navigate(NavigationKind::Orbit, vec2(40., 10.), 400.);
    a.flush_preview_view();
    // Navigating the 3D view that looks through it.
    draw(&mut a, &ctx, SIZE, vec![]);
    a.camera.yaw += 0.3;
    a.sync_camera_view(a.viewport_rect);
    a.flush_camera_view();
    assert_follows(&a, id, "3D view");
    // The item's transform (tools and channels).
    let t = local_transform_for(&a.editor.scene, id, DVec3::new(1., 2., 6.), DQuat::IDENTITY);
    a.run(Command::ItemTransform {
        item: id,
        transform: t.unwrap(),
    });
    assert_eq!(position(&a, id), DVec3::new(1., 2., 6.));
    assert_follows(&a, id, "transform");
    a.run(Command::Undo);
    assert_follows(&a, id, "Undo");
}

#[test]
fn a_wheel_move_is_joined_and_undo_takes_it_back_while_it_waits() {
    let (mut a, id, ctx) = app();
    let (before, undo) = (position(&a, id), a.editor.history.undo.len());
    for _ in 0..3 {
        a.preview_zoom(0.9);
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert_eq!(a.editor.history.undo.len(), undo, "still moving");
    a.run(Command::Undo);
    assert_eq!(a.editor.history.undo.len(), undo);
    assert_eq!(position(&a, id), before);
    assert_follows(&a, id, "after Undo");
    // Left alone, it is written once it has held still.
    for _ in 0..3 {
        a.preview_zoom(0.9);
    }
    std::thread::sleep(SETTLE);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    assert!((position(&a, id) - before).length() > 1e-3);
}

#[test]
fn a_tilted_camera_keeps_its_roll() {
    let (mut a, id, _) = app();
    let eye = DVec3::new(2., 1., 5.);
    let tilted = DQuat::from_rotation_y(0.4) * DQuat::from_rotation_z(0.5);
    let t = local_transform_for(&a.editor.scene, id, eye, tilted).unwrap();
    a.run(Command::ItemTransform {
        item: id,
        transform: t,
    });
    let up = item_frame(&a.editor.scene, id).unwrap().up;
    a.preview_zoom(0.8);
    a.flush_preview_view();
    assert!((position(&a, id) - eye).length() > 1e-3);
    assert!((item_frame(&a.editor.scene, id).unwrap().up - up).length() < 1e-6);
    let camera = orbit_from(&shown(&a), 5.);
    assert!((camera.basis().2 - up).length() < 1e-6);
}

#[test]
fn a_locked_camera_stays_and_the_preview_goes_back_to_it() {
    let (mut a, id, _) = app();
    let before = position(&a, id);
    a.editor
        .scene
        .items
        .iter_mut()
        .find(|i| i.id == id)
        .unwrap()
        .common
        .assembly
        .lock = operandi_core::item_common::Choice::Yes;
    a.preview_navigate(NavigationKind::Orbit, vec2(40., 0.), 400.);
    a.flush_preview_view();
    assert_eq!(position(&a, id), before);
    assert!(a.status.contains("locked"), "{}", a.status);
    assert_follows(&a, id, "locked");
}

#[test]
fn a_move_never_lands_on_a_camera_that_moved_meanwhile() {
    let (mut a, id, _) = app();
    a.preview_navigate(NavigationKind::Orbit, vec2(40., 0.), 400.);
    let t = local_transform_for(&a.editor.scene, id, DVec3::ONE, DQuat::IDENTITY).unwrap();
    a.editor
        .dispatch(Command::ItemTransform {
            item: id,
            transform: t,
        })
        .unwrap();
    let undo = a.editor.history.undo.len();
    assert_follows(&a, id, "the newer place wins");
    a.flush_preview_view();
    assert_eq!(a.editor.history.undo.len(), undo);
    assert_eq!(position(&a, id), DVec3::ONE);
}

#[test]
fn a_scene_without_a_camera_keeps_the_previews_own_view() {
    let mut a = crate::tests::box_app();
    a.camera.view = View::Perspective;
    a.open_preview();
    let scene = a.editor.scene.clone();
    let before = shown(&a);
    a.preview_navigate(NavigationKind::Orbit, vec2(40., 0.), 400.);
    a.flush_preview_view();
    assert!((shown(&a).position - before.position).length() > 1e-3);
    assert!(!preview::renders_differently(&scene, &a.editor.scene));
}

/// The wheel zoom of a Camera view moves the camera on a timer, after the
/// Preview has looked at the scene for that frame. Another frame must
/// follow without the pointer moving.
#[test]
fn a_camera_written_with_no_input_after_it_still_reaches_the_preview() {
    let (mut a, id, ctx) = app();
    for _ in 0..5 {
        draw(&mut a, &ctx, SIZE, vec![]);
        a.poll_preview(&ctx);
    }
    let undo = a.editor.history.undo.len();
    a.camera.distance *= 0.8;
    draw(&mut a, &ctx, SIZE, vec![]);
    std::thread::sleep(SETTLE);
    a.preview.poll_now();
    a.poll_preview(&ctx);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.editor.history.undo.len(), undo + 1, "written this frame");
    assert_follows(&a, id, "wheel");
    let wait = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(wait <= std::time::Duration::from_millis(200), "{wait:?}");
}

/// The whole gesture through the picture itself: nothing is written while
/// the button is held, and the release moves the camera once.
#[test]
fn a_mouse_drag_in_the_picture_moves_the_camera_on_release() {
    let (mut a, id, _) = app();
    let ctx = Context::default();
    let frame = |a: &mut Operandi, events: Vec<Event>| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.preview_panel(ui));
        });
    };
    let press = |at, down| crate::tests::pointer(at, down, Modifiers::NONE);
    let (from, to) = (pos2(500., 350.), pos2(560., 370.));
    let (before, undo) = (position(&a, id), a.editor.history.undo.len());
    frame(&mut a, vec![Event::PointerMoved(from)]);
    frame(&mut a, vec![Event::PointerMoved(from)]);
    frame(&mut a, vec![press(from, true)]);
    for step in 1..=4 {
        let at = from.lerp(to, step as f32 / 4.);
        frame(&mut a, vec![Event::PointerMoved(at)]);
    }
    assert!((shown(&a).position - before).length() > 1e-3, "it shows");
    assert_eq!(a.editor.history.undo.len(), undo, "still held");
    frame(&mut a, vec![press(to, false)]);
    frame(&mut a, vec![]);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
    assert!((position(&a, id) - before).length() > 1e-3);
    assert_follows(&a, id, "after the drag");
}
