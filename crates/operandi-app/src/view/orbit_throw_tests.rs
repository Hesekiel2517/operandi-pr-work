//! Orbit Momentum (orbit_throw.rs): an Alt+Cmd orbit thrown keeps turning
//! and slows to a stop; a plain Alt orbit, a held pointer, a click, a key,
//! Esc or the option off leave the view alone.
use crate::camera::View;
use crate::orbit_throw::{self, Samples};
use crate::tests::{box_app, draw, key, pointer};
use crate::view_nav::Motion;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);
/// The frame time `draw` advances by (egui's default predicted frame).
const FRAME: f64 = 1. / 60.;

/// A steady pointer, `step` points a frame for `frames` frames.
fn steady(step: Vec2, frames: usize) -> Samples {
    let mut s = Samples::default();
    for i in 0..=frames {
        s.note(i as f64 * FRAME, pos2(100., 100.) + step * i as f32);
    }
    s
}

#[test]
fn a_moving_release_throws_at_the_pointer_speed() {
    let s = steady(vec2(10., 0.), 12);
    let v = s.throw_velocity(12. * FRAME).expect("still moving");
    assert!((v.x - 600.).abs() < 1., "10 points a frame is 600/s: {v:?}");
    assert!(v.y.abs() < 1e-3);
    // Released in the frame after the last move: still a throw.
    assert!(s.throw_velocity(13. * FRAME).is_some());
}

#[test]
fn a_pointer_held_still_or_slow_is_no_throw() {
    let s = steady(vec2(10., 0.), 12);
    assert!(
        s.throw_velocity(12. * FRAME + 0.2).is_none(),
        "held still before letting go"
    );
    let slow = steady(vec2(1., 0.), 12);
    assert!(
        slow.throw_velocity(12. * FRAME).is_none(),
        "60/s is a creep"
    );
    assert!(Samples::default().throw_velocity(0.).is_none());
    let mut one = Samples::default();
    one.note(0., pos2(0., 0.));
    assert!(one.throw_velocity(0.).is_none(), "one place has no speed");
}

#[test]
fn a_throw_reads_only_the_last_moments_and_is_capped() {
    // Slow for a long time, then fast at the end: the end decides.
    let mut s = Samples::default();
    for i in 0..60 {
        s.note(i as f64 * FRAME, pos2(i as f32, 0.));
    }
    let base = pos2(59., 0.);
    for i in 1..=6 {
        s.note((59 + i) as f64 * FRAME, base + vec2(20. * i as f32, 0.));
    }
    let v = s.throw_velocity(65. * FRAME).unwrap();
    assert!((v.x - 1200.).abs() < 1., "{v:?}");
    let wild = steady(vec2(500., 0.), 6);
    let v = wild.throw_velocity(6. * FRAME).unwrap();
    assert!((v.length() - orbit_throw::MAX_SPEED).abs() < 1e-2);
}

#[test]
fn the_coast_slows_the_same_at_any_frame_rate() {
    let v = vec2(1000., 0.);
    let (one, after_one) = orbit_throw::coast_step(v, 0.1);
    let (a, half) = orbit_throw::coast_step(v, 0.05);
    let (b, after_two) = orbit_throw::coast_step(half, 0.05);
    assert!((one - (a + b)).length() < 1e-3);
    assert!((after_one - after_two).length() < 1e-3);
    // Over a long time the turn goes on by about speed × TAU.
    let (all, rest) = orbit_throw::coast_step(v, 100.);
    assert!((all.x - 1000. * orbit_throw::TAU as f32).abs() < 1e-2);
    assert!(rest.length() < 1e-6);
}

/// Alt+Cmd: the orbit that can be thrown.
const THROW: Modifiers = Modifiers {
    alt: true,
    mac_cmd: true,
    command: true,
    ctrl: false,
    shift: false,
};

/// Alt+Cmd+left drag from the view's centre, `step` points a frame for
/// `frames` frames; `hold` empty frames before letting go.
fn orbit_drag(a: &mut Operandi, ctx: &Context, step: Vec2, frames: usize, hold: usize) -> Pos2 {
    orbit_drag_with(a, ctx, THROW, step, frames, hold)
}

fn orbit_drag_with(
    a: &mut Operandi,
    ctx: &Context,
    mods: Modifiers,
    step: Vec2,
    frames: usize,
    hold: usize,
) -> Pos2 {
    draw(a, ctx, SIZE, vec![]);
    let mut p = a.viewport_rect.center();
    draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(a, ctx, SIZE, vec![pointer(p, true, mods)]);
    for _ in 0..frames {
        p += step;
        draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    assert!(
        matches!(
            a.navigation.as_ref().map(|g| &g.kind),
            Some(input::GestureKind::Navigate(input::NavigationKind::Orbit))
        ),
        "{mods:?} + left drag orbits"
    );
    for _ in 0..hold {
        draw(a, ctx, SIZE, vec![]);
    }
    draw(a, ctx, SIZE, vec![pointer(p, false, mods)]);
    assert!(a.navigation.is_none());
    p
}

fn perspective_app() -> (Operandi, Context) {
    let mut a = box_app();
    a.camera.view = View::Perspective;
    (a, Context::default())
}

#[test]
fn a_thrown_orbit_keeps_turning_then_stops() {
    let (mut a, ctx) = perspective_app();
    orbit_drag(&mut a, &ctx, vec2(12., 0.), 8, 0);
    assert!(
        matches!(a.view_motion, Some(Motion::Coast { .. })),
        "let go while moving: the view is thrown"
    );
    let mut yaw = a.camera.yaw;
    let mut turns = Vec::new();
    for _ in 0..30 {
        draw(&mut a, &ctx, SIZE, vec![]);
        turns.push(a.camera.yaw - yaw);
        yaw = a.camera.yaw;
    }
    assert!(turns[0] != 0., "the view turns on after the release");
    assert!(
        turns.iter().all(|t| t.signum() == turns[0].signum()),
        "it keeps the drag's direction"
    );
    assert!(
        turns[29].abs() < turns[0].abs() * 0.5,
        "it slows down: {turns:?}"
    );
    // A few seconds later it has stopped by itself.
    for _ in 0..400 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(a.view_motion.is_none(), "the coast ends by itself");
    let yaw = a.camera.yaw;
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.camera.yaw, yaw);
}

#[test]
fn holding_the_pointer_still_before_letting_go_stops_the_view() {
    let (mut a, ctx) = perspective_app();
    orbit_drag(&mut a, &ctx, vec2(12., 0.), 8, 10);
    assert!(a.view_motion.is_none(), "a held pointer throws nothing");
    let yaw = a.camera.yaw;
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.camera.yaw, yaw);
}

#[test]
fn a_click_a_key_or_esc_stops_a_thrown_view() {
    for stop in ["click", "key", "esc"] {
        let (mut a, ctx) = perspective_app();
        let p = orbit_drag(&mut a, &ctx, vec2(0., 12.), 8, 0);
        draw(&mut a, &ctx, SIZE, vec![]);
        assert!(a.view_motion.is_some(), "{stop}: thrown");
        let events = match stop {
            "click" => vec![
                pointer(p, true, Modifiers::NONE),
                pointer(p, false, Modifiers::NONE),
            ],
            "key" => vec![key(Key::F20)],
            _ => vec![key(Key::Escape)],
        };
        draw(&mut a, &ctx, SIZE, events);
        assert!(a.view_motion.is_none(), "{stop} stops the turn");
        let pose = (a.camera.yaw, a.camera.pitch);
        draw(&mut a, &ctx, SIZE, vec![]);
        assert_eq!((a.camera.yaw, a.camera.pitch), pose, "{stop}");
    }
}

#[test]
fn with_orbit_momentum_off_the_view_stops_on_release() {
    let (mut a, ctx) = perspective_app();
    a.input_preferences.options.orbit_momentum = false;
    orbit_drag(&mut a, &ctx, vec2(12., 0.), 8, 0);
    assert!(a.view_motion.is_none());
}

#[test]
fn pan_and_zoom_drags_are_never_thrown() {
    for mods in [
        Modifiers::ALT | Modifiers::SHIFT,
        Modifiers::ALT | Modifiers::CTRL,
    ] {
        let (mut a, ctx) = perspective_app();
        draw(&mut a, &ctx, SIZE, vec![]);
        let mut p = a.viewport_rect.center();
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
        draw(&mut a, &ctx, SIZE, vec![pointer(p, true, mods)]);
        for _ in 0..8 {
            p += vec2(12., 0.);
            draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
        }
        draw(&mut a, &ctx, SIZE, vec![pointer(p, false, mods)]);
        assert!(a.view_motion.is_none(), "{mods:?}");
    }
}

#[test]
fn a_plain_alt_orbit_is_never_thrown() {
    let (mut a, ctx) = perspective_app();
    orbit_drag_with(&mut a, &ctx, Modifiers::ALT, vec2(12., 0.), 8, 0);
    assert!(a.view_motion.is_none(), "only Alt+Cmd throws");
    let yaw = a.camera.yaw;
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.camera.yaw, yaw);
}

#[test]
fn a_cancelled_orbit_leaves_nothing_for_the_next_one_to_throw() {
    let (mut a, ctx) = perspective_app();
    draw(&mut a, &ctx, SIZE, vec![]);
    let mut p = a.viewport_rect.center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(p, true, THROW)]);
    for _ in 0..8 {
        p += vec2(12., 0.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    // A dialog or focus change cancels the fast drag mid-way.
    a.end_gesture();
    draw(&mut a, &ctx, SIZE, vec![pointer(p, false, THROW)]);
    // A slow drag straight after is no throw: the cancelled drag's places
    // don't count towards its speed.
    orbit_drag(&mut a, &ctx, vec2(1., 0.), 2, 0);
    assert!(a.view_motion.is_none(), "nothing thrown");
}
