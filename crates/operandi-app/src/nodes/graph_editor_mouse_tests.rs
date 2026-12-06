//! The Graph Editor driven by the mouse, as a tester uses it (GE-30..45):
//! click a key, drag keys, box-select. The command-level tests live in
//! anim_ui_tests.rs; these check the pointer handling on top.
use crate::tests::{box_app, pointer};
use crate::*;
use operandi_core::animation::{self, ChannelKey};

/// The Graph Editor window's size when it first opens.
const SIZE: egui::Vec2 = egui::vec2(1200., 340.);

/// One frame of the Graph Editor's own window (as on a desktop, where it
/// is a native window of its own), with `events`.
fn draw(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.graph_editor_ui(ui));
    });
}

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        draw(a, ctx, vec![]);
    }
}

/// The box in Items mode with a three-key bounce on pos.Y, the Graph
/// Editor open and the channel picked.
fn bounce_app() -> (Operandi, Context, ChannelKey) {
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
    a.execute("operandi.key.select mode:clear");
    a.execute("operandi.graph.open");
    frames(&mut a, &ctx, 3);
    (a, ctx, y)
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, vec![Event::PointerMoved(at)]);
    draw(a, ctx, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, vec![pointer(at, false, Modifiers::NONE)]);
    frames(a, ctx, 1);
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

fn key_value(a: &Operandi, k: &ChannelKey, frame: f64) -> Option<f64> {
    let rate = a.editor.scene.time.rate;
    let c = &a.editor.scene.animation.channels.get(k)?.curve;
    c.keys
        .iter()
        .find(|key| (animation::frames(rate, key.time) - frame).abs() < 1e-6)
        .map(|key| key.value)
}

#[test]
fn graph_editor_shows_the_curve_with_the_item_selected() {
    let (a, _, y) = bounce_app();
    assert!(a.graph.graph_rect.is_some(), "the graph drew");
    let p = a.graph_key_screen_pos(&y, 12.).expect("key on screen");
    assert!(a.graph.graph_rect.unwrap().contains(p), "{p:?}");
}

#[test]
fn clicking_a_key_selects_it() {
    let (mut a, ctx, y) = bounce_app();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    click(&mut a, &ctx, p);
    let sel = a.editor.live_selected_keys();
    assert_eq!(sel.len(), 1, "{sel:?} status {}", a.status);
}

#[test]
fn dragging_a_key_moves_it_slowly() {
    let (mut a, ctx, y) = bounce_app();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    drag(&mut a, &ctx, p, p + vec2(0., -60.), 12);
    let v = key_value(&a, &y, 12.).expect("key still at 12");
    assert!(v > 0.1, "value {v}, status {}", a.status);
}

#[test]
fn dragging_a_key_moves_it_quickly() {
    let (mut a, ctx, y) = bounce_app();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    drag(&mut a, &ctx, p, p + vec2(0., -60.), 2);
    let v = key_value(&a, &y, 12.).expect("key still at 12");
    assert!(v > 0.1, "value {v}, status {}", a.status);
}

#[test]
fn dragging_a_key_sideways_moves_it_in_time() {
    let (mut a, ctx, y) = bounce_app();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    let q = a.graph_key_screen_pos(&y, 24.).unwrap();
    let per_frame = (q.x - p.x) / 12.;
    drag(&mut a, &ctx, p, p + vec2(per_frame * 3., 0.), 8);
    assert!(key_value(&a, &y, 12.).is_none(), "still at 12");
    assert!(key_value(&a, &y, 15.).is_some(), "moved to 15");
}

#[test]
fn box_dragging_selects_keys() {
    let (mut a, ctx, y) = bounce_app();
    let p0 = a.graph_key_screen_pos(&y, 0.).unwrap();
    let p12 = a.graph_key_screen_pos(&y, 12.).unwrap();
    let from = pos2(p0.x - 15., p0.y.min(p12.y) - 15.);
    let to = pos2(p12.x + 15., p0.y.max(p12.y) + 15.);
    drag(&mut a, &ctx, from, to, 8);
    assert_eq!(a.editor.live_selected_keys().len(), 2);
}

#[test]
fn a_key_drag_is_one_undo_step() {
    let (mut a, ctx, y) = bounce_app();
    let steps = a.editor.history.undo.len();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    drag(&mut a, &ctx, p, p + vec2(0., -60.), 6);
    // Selecting the grabbed key is no undo step; the move is one.
    assert_eq!(a.editor.history.undo.len(), steps + 1);
}

#[test]
fn dragging_a_retime_marker_stretches_the_timing() {
    let (mut a, ctx, y) = bounce_app();
    a.execute("operandi.graph.view retime:true");
    a.graph.retime_marks = vec![12.];
    frames(&mut a, &ctx, 2);
    let p12 = a.graph_key_screen_pos(&y, 12.).unwrap();
    let p24 = a.graph_key_screen_pos(&y, 24.).unwrap();
    let per_frame = (p24.x - p12.x) / 12.;
    let strip_y = a.graph.graph_rect.unwrap().bottom() + 11.;
    let at = pos2(p12.x, strip_y);
    drag(&mut a, &ctx, at, at - vec2(per_frame * 3., 0.), 2);
    assert!(key_value(&a, &y, 12.).is_none(), "key still at 12");
    assert!(key_value(&a, &y, 9.).is_some(), "key moved to 9");
}

/// Press at `from` and move to `to` in `steps` frames, without letting
/// go, then one more frame held still: the graph draws before it reads a
/// frame's pointer, so what it shows is a frame behind the last move.
fn press_and_move(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2, steps: usize) {
    draw(a, ctx, vec![Event::PointerMoved(from)]);
    draw(a, ctx, vec![pointer(from, true, Modifiers::NONE)]);
    for k in 1..=steps {
        let p = from + (to - from) * (k as f32 / steps as f32);
        draw(a, ctx, vec![Event::PointerMoved(p)]);
    }
    frames(a, ctx, 1);
}

/// The curve the graph drew for `k` this frame: the drag's preview if
/// there is one, else the scene's.
fn drawn_curve(a: &Operandi, k: &ChannelKey) -> operandi_core::anim_curve::Curve {
    a.graph
        .preview
        .iter()
        .find(|p| p.channel == *k)
        .map(|p| p.curve.clone())
        .unwrap_or_else(|| a.editor.scene.animation.channels[k].curve.clone())
}

/// #716: while a key is dragged the curve follows it, not only the key's
/// dot; let go, the scene keeps exactly the curve that was drawn.
#[test]
fn the_curve_follows_a_dragged_key_before_it_is_let_go() {
    let (mut a, ctx, y) = bounce_app();
    let before = a.editor.scene.animation.channels[&y].curve.clone();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    let to = p + vec2(0., -60.);
    press_and_move(&mut a, &ctx, p, to, 6);
    let during = drawn_curve(&a, &y);
    assert_eq!(
        a.editor.scene.animation.channels[&y].curve, before,
        "not kept yet"
    );
    let rate = a.editor.scene.time.rate;
    let mid = animation::at_frames(rate, 12.);
    let key = during.key_at(mid).expect("the key stays at frame 12");
    assert!(during.keys[key].value > 0.1, "{:?}", during.keys[key]);
    // Between the keys too, not only at the dragged one.
    let at6 = animation::at_frames(rate, 6.);
    assert!((during.value_at(at6) - before.value_at(at6)).abs() > 1e-3);
    draw(&mut a, &ctx, vec![pointer(to, false, Modifiers::NONE)]);
    frames(&mut a, &ctx, 1);
    assert_eq!(a.editor.scene.animation.channels[&y].curve, during);
    assert!(a.graph.preview.is_empty(), "no preview once dropped");
}

/// #716: in Normalised view a drag moves keys in time only; the drawn
/// curve agrees (the key's dot used to follow the pointer up anyway).
#[test]
fn a_normalised_drag_previews_no_value_change() {
    let (mut a, ctx, y) = bounce_app();
    a.graph.normalised = true;
    frames(&mut a, &ctx, 2);
    let before = a.editor.scene.animation.channels[&y].curve.clone();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    press_and_move(&mut a, &ctx, p, p + vec2(0., -40.), 4);
    assert_eq!(drawn_curve(&a, &y), before);
}

/// #714/#716: a selected key's slope handle drags (GE-50), the curve
/// follows it while dragging, and the drop keeps what was drawn.
#[test]
fn dragging_a_slope_handle_reshapes_the_curve_as_it_moves() {
    let (mut a, ctx, y) = bounce_app();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    click(&mut a, &ctx, p);
    let before = a.editor.scene.animation.channels[&y].curve.clone();
    let end = a
        .graph_handle_screen_pos(&y, 12., false)
        .expect("the out handle shows on the selected key");
    let to = end + vec2(0., -50.);
    press_and_move(&mut a, &ctx, end, to, 6);
    let during = drawn_curve(&a, &y);
    assert_ne!(during, before, "the curve follows the handle");
    draw(&mut a, &ctx, vec![pointer(to, false, Modifiers::NONE)]);
    frames(&mut a, &ctx, 1);
    let after = &a.editor.scene.animation.channels[&y].curve;
    assert_eq!(*after, during, "status {}", a.status);
}

/// #719 review: a handle dragged across as well as up changes its weight
/// too; the curve drawn while dragging is still exactly the one kept
/// (the weight isn't rounded only on the way to the command).
#[test]
fn a_handle_drag_that_changes_the_weight_keeps_the_drawn_curve() {
    let (mut a, ctx, y) = bounce_app();
    let p = a.graph_key_screen_pos(&y, 12.).unwrap();
    click(&mut a, &ctx, p);
    let end = a.graph_handle_screen_pos(&y, 12., false).unwrap();
    // Further out in time and up: a longer handle at a new angle.
    let to = end + vec2((end.x - p.x) * 0.73, -37.);
    press_and_move(&mut a, &ctx, end, to, 5);
    let during = drawn_curve(&a, &y);
    let rate = a.editor.scene.time.rate;
    let j = during.key_at(animation::at_frames(rate, 12.)).unwrap();
    assert!(
        (during.keys[j].weight_out - 1.).abs() > 0.05,
        "the drag changes the weight: {:?}",
        during.keys[j]
    );
    draw(&mut a, &ctx, vec![pointer(to, false, Modifiers::NONE)]);
    frames(&mut a, &ctx, 1);
    assert_eq!(
        a.editor.scene.animation.channels[&y].curve, during,
        "status {}",
        a.status
    );
}
