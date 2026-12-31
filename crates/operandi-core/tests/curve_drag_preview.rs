//! A curve drag's preview (`Editor::show_curve_preview`): the scene is
//! what letting go would leave, nothing goes into the history, and the
//! scene is as it was at the press after a cancel or when anything else
//! arrives mid-drag.
use operandi_core::anim::curve_drag_preview::PreviewCurves;
use operandi_core::anim_graph::offset_preview;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    command_line::run_line(e, text)
        .expect("a headless command line")
        .unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn value(e: &Editor, k: &ChannelKey) -> f64 {
    animation::read(&e.scene, k).unwrap()
}

/// A mesh with keys on pos.X at frames 0, 10 and 20, the middle one
/// selected, at frame 10.
fn keyed() -> (Editor, ChannelKey) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let x = ChannelKey::new(e.scene.active().unwrap().id, "pos.X");
    for (f, v) in [(0, 0.), (10, 1.), (20, 0.)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{} frame:{f} value:{v}", x.text()),
        );
    }
    ok(&mut e, &format!("operandi.key.select keys:{}@10", x.text()));
    ok(&mut e, "operandi.time.set frame:10");
    (e, x)
}

/// The selected keys moved up by `dv`, as the graph editor previews them.
fn moved(e: &Editor, dv: f64) -> PreviewCurves {
    let (snap, rate) = (e.scene.animation.settings.snap, e.scene.time.rate);
    e.offset_targets(false)
        .into_iter()
        .map(|(k, keys)| {
            let curve = &e.scene.animation.channels[&k].curve;
            let (curve, _) = offset_preview(curve, &keys, 0., dv, snap, rate).unwrap();
            (k, curve)
        })
        .collect()
}

#[test]
fn the_preview_is_what_the_drop_leaves_and_has_no_history() {
    let (mut e, x) = keyed();
    // Something to redo: a preview must not clear it.
    ok(&mut e, "operandi.key.offset frames:0 value:3");
    e.dispatch(Command::Undo).unwrap();
    let start = e.scene.clone();
    let (steps, redo) = (e.history.undo.len(), e.history.redo.len());
    assert!(redo > 0);
    for dv in [0.5, 1., 2.] {
        e.curve_preview_aside();
        assert!(
            e.scene == start,
            "the graph works on the curves at the press"
        );
        let curves = moved(&e, dv);
        assert!(e.show_curve_preview(curves.clone()));
        assert!((value(&e, &x) - (1. + dv)).abs() < 1e-9);
        assert!(
            animation::pending(&e.scene).is_empty(),
            "not an unkeyed edit"
        );
        let revision = e.revision;
        assert!(!e.show_curve_preview(curves), "nothing new to draw");
        assert_eq!(e.revision, revision);
    }
    assert!(!e.backup_ready(), "a held drag isn't committed work");
    assert_eq!((e.history.undo.len(), e.history.redo.len()), (steps, redo));
    let shown = e.scene.clone();
    // The drop's own command: it finds the scene as at the press.
    ok(&mut e, "operandi.key.offset frames:0 value:2");
    assert!(!e.curve_preview_held());
    assert!(e.scene == shown, "the drop keeps what was shown");
    assert_eq!(e.history.undo.len(), steps + 1, "ONE step for the drag");
    assert!(e.backup_ready());
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene == start);
}

#[test]
fn cancel_and_interruptions_put_the_scene_back() {
    let (mut e, _) = keyed();
    let start = e.scene.clone();
    let steps = e.history.undo.len();
    let curves = moved(&e, 1.);
    e.show_curve_preview(curves.clone());
    assert!(e.cancel_curve_preview());
    assert!(e.scene == start);
    // Dragged back to where it started: no curves differ.
    e.show_curve_preview(curves.clone());
    assert!(e.show_curve_preview(PreviewCurves::new()));
    assert!(e.scene == start && !e.curve_preview_held());
    // Cancelled while set aside.
    e.show_curve_preview(curves.clone());
    e.curve_preview_aside();
    e.cancel_curve_preview();
    assert!(e.scene == start);
    // Undo mid-drag undoes the step before the drag, not the drag.
    e.show_curve_preview(curves.clone());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.history.undo.len(), steps - 1);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.animation == start.animation);
    // Another scene's tab.
    e.show_curve_preview(curves);
    let mut other = Editor::default();
    e.swap_document_state(&mut other);
    assert!(other.scene.animation == start.animation);
    assert!(!e.curve_preview_held() && !other.curve_preview_held());
}

#[test]
fn a_channel_the_drag_no_longer_changes_goes_back() {
    let (mut e, x) = keyed();
    let y = ChannelKey::new(x.item, "pos.Y");
    ok(
        &mut e,
        &format!("operandi.key.add channel:{} frame:10 value:4", y.text()),
    );
    ok(
        &mut e,
        &format!("operandi.key.select keys:{}@10,{}@10", x.text(), y.text()),
    );
    let mut curves = moved(&e, 1.);
    e.show_curve_preview(curves.clone());
    assert_eq!((value(&e, &x), value(&e, &y)), (2., 5.));
    curves.remove(&y);
    assert!(e.show_curve_preview(curves));
    assert_eq!((value(&e, &x), value(&e, &y)), (2., 4.));
}

/// Playback goes on during a drag: the curve being dragged plays.
#[test]
fn a_time_change_keeps_the_preview() {
    let (mut e, x) = keyed();
    let start = e.scene.animation.clone();
    let curves = moved(&e, 1.);
    e.show_curve_preview(curves);
    let rate = e.scene.time.rate;
    e.set_current_time(animation::at_frames(rate, 20.), true)
        .unwrap();
    assert!((value(&e, &x) - 0.).abs() < 1e-9);
    e.set_current_time(animation::at_frames(rate, 10.), true)
        .unwrap();
    assert!((value(&e, &x) - 2.).abs() < 1e-9);
    assert!(e.curve_preview_held());
    e.cancel_curve_preview();
    assert!(e.scene.animation == start);
    assert!((value(&e, &x) - 1.).abs() < 1e-9);
}

/// SK-01: Setup mode shows the setup values, whatever a curve does.
#[test]
fn setup_mode_shows_no_change() {
    let (mut e, x) = keyed();
    ok(&mut e, "operandi.anim.setup on:true");
    let shown = value(&e, &x);
    let curves = moved(&e, 1.);
    e.show_curve_preview(curves);
    assert_eq!(value(&e, &x), shown);
}
