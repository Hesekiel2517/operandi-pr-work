//! Game Navigation against GAME-NAVIGATION.md's measured numbers
//! (GNV-01..22), through the window's own input.
use crate::camera::View;
use crate::tests::{box_app, draw};
use crate::view::game_navigation::COMMAND;
use crate::*;
use glam::dvec3;
use operandi_core::camera_light::item_frame;

const SIZE: Vec2 = vec2(1200., 800.);

fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// A box scene with the eye level at (0, 0, 5) looking at the origin, and
/// Game Navigation on.
fn walking(ctx: &Context) -> Operandi {
    let mut a = box_app();
    a.camera.view = View::Perspective;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 5.;
    (a.camera.yaw, a.camera.pitch) = (0., 0.);
    let _ = draw(&mut a, ctx, SIZE, vec![]);
    a.execute(COMMAND);
    assert!(a.game_navigation.on, "{}", a.status);
    a
}

fn send(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    let _ = draw(a, ctx, SIZE, events);
}

fn eye(a: &Operandi) -> DVec3 {
    a.camera.basis().0
}

/// Holds `held` for `seconds` in tenths and gives how far the eye went.
fn walk(a: &mut Operandi, ctx: &Context, held: Key, seconds: usize) -> DVec3 {
    send(a, ctx, vec![key(held, true)]);
    let from = eye(a);
    for _ in 0..seconds * 10 {
        a.game_navigation_step(0.1);
    }
    let went = eye(a) - from;
    send(a, ctx, vec![key(held, false)]);
    went
}

#[track_caller]
fn near(got: DVec3, want: DVec3) {
    assert!(got.abs_diff_eq(want, 1e-6), "{got} is not {want}");
}

/// GNV-05, GNV-11, GNV-13.
#[test]
fn keys_walk_at_the_measured_speed() {
    let ctx = Context::default();
    let mut a = walking(&ctx);
    near(walk(&mut a, &ctx, Key::W, 2), DVec3::Z * -0.4);
    near(walk(&mut a, &ctx, Key::S, 2), DVec3::Z * 0.4);
    near(walk(&mut a, &ctx, Key::A, 1), DVec3::X * -0.2);
    near(walk(&mut a, &ctx, Key::D, 1), DVec3::X * 0.2);
    near(walk(&mut a, &ctx, Key::Space, 1), DVec3::Y * 0.2);
    near(walk(&mut a, &ctx, Key::C, 1), DVec3::Y * -0.2);
    // Looking 32 degrees down: along the view, or level at the same speed.
    a.camera.look_by(0., 32.);
    let (sin, cos) = 32f64.to_radians().sin_cos();
    near(
        walk(&mut a, &ctx, Key::W, 2),
        dvec3(0., -0.4 * sin, -0.4 * cos),
    );
    send(&mut a, &ctx, vec![key(Key::F, true)]);
    near(walk(&mut a, &ctx, Key::W, 2), DVec3::Z * -0.4);
}

/// GNV-06, GNV-17: the mouse looks, with no button held.
#[test]
fn the_mouse_looks_round() {
    let ctx = Context::default();
    let mut a = walking(&ctx);
    let from = eye(&a);
    let travel = |x: f32, y: f32| Event::MouseMoved(vec2(x, y));
    send(&mut a, &ctx, vec![travel(100., 0.)]);
    near(eye(&a), from);
    let forward = a.camera.basis().3;
    let turned = forward.x.atan2(-forward.z).to_degrees();
    assert!((turned - 29.).abs() < 1e-3, "right is right: {turned}");
    send(&mut a, &ctx, vec![travel(0., 100.)]);
    let down = |a: &Operandi| -a.camera.basis().3.y.asin().to_degrees();
    assert!((down(&a) - 29.).abs() < 1e-3, "down is down: {}", down(&a));
    send(&mut a, &ctx, vec![key(Key::Y, true), travel(0., 100.)]);
    assert!(down(&a).abs() < 1e-3, "and up with Invert Y: {}", down(&a));
}

/// GNV-04, GNV-14 and the switches of GNV-03.
#[test]
fn speeds_step_and_reset() {
    let ctx = Context::default();
    let mut a = walking(&ctx);
    let press = |a: &mut Operandi, k: Key| send(a, &ctx, vec![key(k, true), key(k, false)]);
    press(&mut a, Key::Equals);
    press(&mut a, Key::Plus);
    press(&mut a, Key::CloseBracket);
    assert!((a.game_navigation.speed - 1.02).abs() < 1e-9);
    assert!((a.game_navigation.turn_speed - 1.1).abs() < 1e-9);
    for _ in 0..20 {
        press(&mut a, Key::OpenBracket);
    }
    assert!((a.game_navigation.turn_speed - 0.1).abs() < 1e-9);
    press(&mut a, Key::G);
    press(&mut a, Key::I);
    a.camera.look_by(40., 10.);
    press(&mut a, Key::R);
    near(eye(&a), DVec3::Z * 5.);
    let g = &a.game_navigation;
    assert_eq!((g.speed, g.turn_speed), (1., 1.));
    assert!(g.collision && g.show_info && g.fly && !g.invert_y);
}

/// GNV-15: Esc alone leaves, where you walked to, and the keys in between
/// ran nothing else. The switches are there the next time (GNV-03).
#[test]
fn escape_leaves_and_the_tool_stays() {
    let ctx = Context::default();
    let mut a = walking(&ctx);
    a.run(Command::Activate(Tool::Move));
    let undo = a.editor.history.undo.len();
    let mode = a.editor.scene.selection.mode;
    walk(&mut a, &ctx, Key::W, 1);
    send(&mut a, &ctx, vec![key(Key::G, true), key(Key::Q, true)]);
    let at = eye(&a);
    send(&mut a, &ctx, vec![key(Key::Escape, true)]);
    send(&mut a, &ctx, vec![key(Key::Escape, false)]);
    assert!(!a.game_navigation.on);
    near(eye(&a), at);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
    assert_eq!(a.editor.history.undo.len(), undo);
    assert_eq!(a.editor.scene.selection.mode, mode);
    a.execute(COMMAND);
    assert!(a.game_navigation.collision);
}

/// GNV-12: Collision stops 2 cm before a surface; off, you go through.
#[test]
fn collision_stops_before_a_mesh() {
    let ctx = Context::default();
    let mut a = walking(&ctx);
    let front = a
        .editor
        .scene
        .active()
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|p| p.z)
        .fold(f64::MIN, f64::max);
    a.camera.target.z = front + 0.1 - 5.;
    walk(&mut a, &ctx, Key::W, 1);
    assert!(eye(&a).z < front, "through it");
    a.camera.target.z = front + 0.1 - 5.;
    send(&mut a, &ctx, vec![key(Key::G, true)]);
    walk(&mut a, &ctx, Key::W, 1);
    assert!((eye(&a).z - front - 0.02).abs() < 1e-4, "{}", eye(&a).z);
}

/// GNV-20, GNV-21: in a Camera view the camera moves once, on leaving.
#[test]
fn a_camera_view_writes_the_walk_as_one_step() {
    let ctx = Context::default();
    let mut a = Operandi::empty();
    a.initialize_new_document();
    let id = a.editor.scene.render_camera().unwrap();
    a.enter_camera_view();
    send(&mut a, &ctx, vec![]);
    let place = |a: &Operandi| item_frame(&a.editor.scene, id).unwrap().position;
    let (start, undo) = (place(&a), a.editor.history.undo.len());
    a.execute(COMMAND);
    walk(&mut a, &ctx, Key::W, 2);
    send(&mut a, &ctx, vec![Event::MouseMoved(vec2(50., 0.))]);
    walk(&mut a, &ctx, Key::D, 1);
    assert_eq!(place(&a), start, "not while walking");
    let at = eye(&a);
    send(&mut a, &ctx, vec![key(Key::Escape, true)]);
    near(place(&a), at);
    assert_eq!(a.editor.history.undo.len(), undo + 1);
}

/// GNV-22: Auto Key for everything keys the selected camera's place and
/// turn, not its scale.
#[test]
fn auto_key_keys_the_walked_camera() {
    let ctx = Context::default();
    let mut a = Operandi::empty();
    a.initialize_new_document();
    a.editor
        .set_auto_key(operandi_core::animation::AutoKey::All)
        .unwrap();
    let camera = a.editor.scene.render_camera();
    a.run(Command::SelectItem(camera));
    a.enter_camera_view();
    send(&mut a, &ctx, vec![]);
    a.execute(COMMAND);
    walk(&mut a, &ctx, Key::W, 2);
    walk(&mut a, &ctx, Key::D, 2);
    send(&mut a, &ctx, vec![Event::MouseMoved(vec2(50., 30.))]);
    send(&mut a, &ctx, vec![key(Key::Escape, true)]);
    let channels = &a.editor.scene.animation.channels;
    let keyed: std::collections::BTreeSet<&str> =
        channels.keys().map(|k| k.channel.as_str()).collect();
    // Only what changed: a walk never rolls the camera.
    for want in ["pos.X", "pos.Y", "pos.Z", "rot.X", "rot.Y"] {
        assert!(keyed.contains(want), "{want}: {keyed:?}");
    }
    assert!(!keyed.iter().any(|c| c.starts_with("scl")), "{keyed:?}");
}

/// GNV-01: a flat view refuses, saying why.
#[test]
fn a_flat_view_says_why_not() {
    let mut a = box_app();
    a.camera.view = View::Top;
    a.execute(COMMAND);
    assert!(!a.game_navigation.on);
    assert!(a.status.contains("Perspective or Camera"), "{}", a.status);
}
