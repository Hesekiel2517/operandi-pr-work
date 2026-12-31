//! RCT-01..07 (UIC-320): a right-click that doesn't move, with a modeling
//! tool picked.
use super::click_start_tests::{BUILD_ON_THE_SELECTION, SIZE, app, picked, screen};
use crate::tests::draw;
use crate::*;

fn right_click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    click(a, ctx, at, PointerButton::Secondary);
}
fn click(a: &mut Operandi, ctx: &Context, at: Pos2, button: PointerButton) {
    let event = |pressed| Event::PointerButton {
        pos: at,
        pressed,
        modifiers: Modifiers::NONE,
        button,
    };
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![event(true)]);
    draw(a, ctx, SIZE, vec![event(false)]);
    draw(a, ctx, SIZE, vec![]);
}
fn menu_open(ctx: &Context) -> bool {
    egui::Popup::is_id_open(ctx, Id::new("selection-context"))
}

/// RCT-02..04: the tools that build on the selection keep the mesh, their
/// handles and their numbers, and no menu opens, on the mesh or beside it.
#[test]
fn selection_tools_ignore_a_right_click() {
    let ctx = Context::default();
    for (tool, mode) in BUILD_ON_THE_SELECTION {
        let (mut a, before) = picked(&ctx, tool, mode);
        let r = a.viewport_rect;
        let handles = a.handles(r);
        let params = a.editor.session.live.as_ref().unwrap().params.clone();
        for at in [r.left_top() + vec2(120., 120.), screen(&a, DVec3::ZERO)] {
            right_click(&mut a, &ctx, at);
            assert!(!menu_open(&ctx), "{tool:?}: no menu");
            assert_eq!(a.editor.scene, before, "{tool:?}");
            assert_eq!(a.handles(r), handles, "{tool:?}: handles stay");
            let now = &a.editor.session.live.as_ref().unwrap().params;
            assert_eq!(*now, params, "{tool:?}: numbers stay");
        }
        a.run(Command::Drop);
        assert_eq!(a.editor.scene, before, "{tool:?}: dropped");
        assert!(a.editor.history.undo.is_empty(), "{tool:?}");
    }
}

/// RCT-06: a right-click starts Bend at the click, then moves its centre;
/// neither changes the mesh.
#[test]
fn right_click_starts_bend_and_moves_its_centre() {
    let ctx = Context::default();
    let mut a = app(&ctx, Mode::Vertex);
    a.run(Command::ActionContext(ActionContext {
        center: CenterMode::Automatic,
        axis: AxisOrientation::World,
    }));
    let before = a.editor.scene.clone();
    a.execute("bend");
    assert_eq!(a.editor.armed_tool(), Some(Tool::Bend), "{}", a.status);
    for p in [DVec3::new(0.5, -0.5, 1.), DVec3::new(-0.6, 0.4, 1.)] {
        let at = screen(&a, p);
        right_click(&mut a, &ctx, at);
        assert!(!a.editor.is_armed() && !menu_open(&ctx), "{}", a.status);
        let base = a.editor.session.live.as_ref().unwrap().params.bend.base;
        assert!(base.distance(p) < 1e-3, "{base} should be at {p}");
        assert_eq!(a.editor.scene, before);
    }
}

/// RCT-06: Taper too.
#[test]
fn right_click_starts_taper_and_moves_its_centre() {
    let ctx = Context::default();
    let mut a = app(&ctx, Mode::Vertex);
    a.run(Command::ActionContext(ActionContext {
        center: CenterMode::Automatic,
        axis: AxisOrientation::World,
    }));
    let before = a.editor.scene.clone();
    a.execute("taper");
    assert!(a.editor.is_armed(), "{}", a.status);
    for p in [DVec3::new(0.5, -0.5, 1.), DVec3::new(-0.6, 0.4, 1.)] {
        let at = screen(&a, p);
        right_click(&mut a, &ctx, at);
        assert!(!a.editor.is_armed() && !menu_open(&ctx), "{}", a.status);
        let live = a.editor.session.live.as_ref().unwrap();
        let center = live.action_frame.unwrap().center;
        assert!(
            (center - p).truncate().length() < 1e-3,
            "{center} should be at {p}"
        );
        assert_eq!(a.editor.scene, before);
    }
}

/// RCT-Q01: the waiting tools nobody has measured still ignore it.
#[test]
fn unmeasured_waiting_tools_keep_waiting() {
    let ctx = Context::default();
    let mut a = app(&ctx, Mode::Vertex);
    a.execute("shear");
    assert!(a.editor.is_armed(), "{}", a.status);
    let at = screen(&a, DVec3::new(0.5, -0.5, 1.));
    right_click(&mut a, &ctx, at);
    assert!(a.editor.is_armed(), "{}", a.status);
}

/// UIC-77: a middle-click on a tool that has made nothing yet changes
/// nothing either; there is nothing to repeat or clone.
#[test]
fn selection_tools_ignore_a_middle_click_before_the_first_drag() {
    let ctx = Context::default();
    for (tool, mode) in BUILD_ON_THE_SELECTION {
        let (mut a, before) = picked(&ctx, tool, mode);
        if tool.is_smooth_shift() {
            // An Offset remembered from last time.
            let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
            p.smooth_shift.offset = 0.5;
            a.run(Command::ConfigureSmoothShift(p.smooth_shift));
        }
        let at = a.viewport_rect.left_top() + vec2(120., 120.);
        click(&mut a, &ctx, at, PointerButton::Middle);
        assert_eq!(a.editor.scene, before, "{tool:?}: {}", a.status);
    }
}
