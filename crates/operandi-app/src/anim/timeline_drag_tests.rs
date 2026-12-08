//! The timeline driven by the mouse (TL-41..53): key, marker and range
//! drags grab what was under the pointer when the button went down.
use crate::tests::{box_app, pointer};
use crate::*;
use operandi_core::animation::{self, ChannelKey};

/// The tall strip's size in these tests.
const SIZE: egui::Vec2 = egui::vec2(1200., 300.);

/// One frame of the timeline strip alone, with `events`.
fn draw(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| a.timeline_ui(ui));
    });
}

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        draw(a, ctx, vec![]);
    }
}

/// The box in Items mode with keys on pos.Y at 0, 12 and 24, a marker at
/// 12, the tall strip open.
fn keyed_app() -> (Operandi, Context, ChannelKey) {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    let y = ChannelKey::new(id, "pos.Y");
    for (f, v) in [(0, 2.), (12, 0.), (24, 2.)] {
        a.execute(&format!(
            "operandi.key.add channel:{} frame:{f} value:{v}",
            y.text()
        ));
    }
    a.execute("operandi.time.range start:0 end:48");
    a.execute("operandi.marker.add frame:12");
    a.execute("operandi.marker.select ids:");
    a.execute("operandi.key.select mode:clear");
    a.execute("operandi.anim.timeline open:tall");
    frames(&mut a, &ctx, 3);
    (a, ctx, y)
}

/// Press at `from`, move to `to` in `steps` frames, release.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2, steps: usize) {
    draw(a, ctx, vec![Event::PointerMoved(from)]);
    draw(a, ctx, vec![pointer(from, true, Modifiers::NONE)]);
    for k in 1..=steps {
        let p = from + (to - from) * (k as f32 / steps as f32);
        draw(a, ctx, vec![Event::PointerMoved(p)]);
    }
    draw(a, ctx, vec![pointer(to, false, Modifiers::NONE)]);
    frames(a, ctx, 1);
}

fn has_key(a: &Operandi, k: &ChannelKey, frame: f64) -> bool {
    let rate = a.editor.scene.time.rate;
    a.editor.scene.animation.channels[k]
        .curve
        .keys
        .iter()
        .any(|key| (animation::frames(rate, key.time) - frame).abs() < 1e-6)
}

#[test]
fn dragging_a_key_on_the_track_row_moves_it() {
    let (mut a, ctx, y) = keyed_app();
    let (x12, rows) = a.timeline_test_points(12.);
    let (x15, _) = a.timeline_test_points(15.);
    let at = pos2(x12, rows[2]);
    drag(&mut a, &ctx, at, pos2(x15, rows[2]), 2);
    assert!(
        !has_key(&a, &y, 12.),
        "key still at 12, status {}",
        a.status
    );
    assert!(has_key(&a, &y, 15.), "key not at 15");
}

#[test]
fn dragging_a_marker_moves_it() {
    let (mut a, ctx, _) = keyed_app();
    let (x12, rows) = a.timeline_test_points(12.);
    let (x15, _) = a.timeline_test_points(15.);
    drag(&mut a, &ctx, pos2(x12, rows[0]), pos2(x15, rows[0]), 2);
    let rate = a.editor.scene.time.rate;
    let at: Vec<f64> = a
        .editor
        .visible_markers()
        .iter()
        .map(|m| animation::frames(rate, m.time))
        .collect();
    assert_eq!(at, vec![15.], "status {}", a.status);
}

#[test]
fn dragging_the_range_start_moves_it() {
    let (mut a, ctx, _) = keyed_app();
    let (x0, rows) = a.timeline_test_points(0.);
    let (x6, _) = a.timeline_test_points(6.);
    drag(&mut a, &ctx, pos2(x0, rows[1]), pos2(x6, rows[1]), 2);
    let rate = a.editor.scene.time.rate;
    let (r0, r1) = animation::current_range(&a.editor.scene);
    assert_eq!(
        (animation::frames(rate, r0), animation::frames(rate, r1)),
        (6., 48.)
    );
}
