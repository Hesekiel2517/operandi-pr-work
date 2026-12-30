//! Bend++ in the app: its button, its handles and its rows.
use super::deform_tab_tests::{click, deform_tab, drag, screen};
use crate::viewport::deform_box_view::BoxPart;
use crate::*;
use operandi_core::BendBoxOptions;

fn options(a: &Operandi) -> BendBoxOptions {
    a.editor.session.live.as_ref().unwrap().params.bend_box
}
fn vertices(a: &Operandi) -> Vec<DVec3> {
    a.editor.scene.active().unwrap().mesh.vertices.clone()
}
/// The front view with Bend++ started from its button on a 2 m box.
fn started(ctx: &Context) -> Operandi {
    let mut a = deform_tab(ctx);
    click(&mut a, ctx, "Bend++");
    assert_eq!(a.editor.live_tool_label(), Some("Bend++"), "{}", a.status);
    a
}

#[test]
fn a_click_changes_nothing_and_a_drag_anywhere_bends() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let before = vertices(&a);
    let r = a.viewport_rect;
    let empty = screen(&a, options(&a).area.end(true)) + vec2(150., -5.);
    assert_eq!(a.bend_box_hit(empty, r), None);
    drag(&mut a, &ctx, empty, Vec2::ZERO);
    assert_eq!((vertices(&a), options(&a).strength), (before.clone(), 0.));
    drag(&mut a, &ctx, empty, vec2(100., 0.));
    let strength = options(&a).strength;
    assert!((strength - 1_f64.to_degrees()).abs() < 0.5, "{strength}");
    assert_ne!(vertices(&a), before);
}

#[test]
fn the_ball_bends_the_way_it_is_dragged() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    let ball = screen(&a, a.bend_box_ball(&options(&a), r).unwrap());
    assert_eq!(a.bend_box_hit(ball, r), Some(BoxPart::Strength));
    let fitted = options(&a).area;
    drag(&mut a, &ctx, ball, vec2(60., 0.));
    assert!(options(&a).strength > 5., "{}", options(&a).strength);
    // It leans to the right, and the ball went along.
    let moved = screen(&a, a.bend_box_ball(&options(&a), r).unwrap());
    assert!(moved.x > ball.x + 20., "{ball} to {moved}");
    drag(&mut a, &ctx, moved, vec2(-120., 0.));
    assert!(options(&a).strength < 0., "{}", options(&a).strength);
    assert_eq!(options(&a).area, fitted);
}

#[test]
fn the_ends_set_the_bent_part_and_the_ring_turns_it() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let r = a.viewport_rect;
    let area = options(&a).area;
    let top = screen(&a, area.end(true));
    assert_eq!(a.bend_box_hit(top, r), Some(BoxPart::Top));
    drag(&mut a, &ctx, top, vec2(0., 50.));
    let shorter = options(&a).area;
    assert!(shorter.length() < area.length() - 0.05);
    assert!((shorter.end(false) - area.end(false)).length() < 1e-9);
    assert_eq!(options(&a).strength, 0.);
    // The ring is seen edge-on from the front; its near side goes right.
    let ring = screen(&a, area.end(false)) + vec2(40., 0.);
    assert_eq!(a.bend_box_hit(ring, r), Some(BoxPart::Direction));
    drag(&mut a, &ctx, ring, vec2(30., 0.));
    assert!(
        options(&a).direction.abs() > 10.,
        "{}",
        options(&a).direction
    );
}

#[test]
fn rows_scripts_and_fit() {
    let ctx = Context::default();
    let mut a = started(&ctx);
    let fitted = options(&a).area;
    a.execute("tool.attr operandi.bendBox strength 90");
    assert!((options(&a).strength - 90.).abs() < 1e-9, "{}", a.status);
    a.execute("tool.attr operandi.bendBox boxSize1 0.5");
    assert!(
        (options(&a).area.length() - 0.5).abs() < 1e-9,
        "{}",
        a.status
    );
    // A box with no length along its Axis is refused.
    a.execute("tool.attr operandi.bendBox boxSize1 0");
    assert!(
        (options(&a).area.length() - 0.5).abs() < 1e-9,
        "{}",
        a.status
    );
    a.run(Command::FitDeformBox);
    assert_eq!(options(&a).area, fitted);
    a.run(Command::Drop);
    a.execute("tool.set operandi.bendBox on");
    assert_eq!(a.editor.live_tool_label(), Some("Bend++"), "{}", a.status);
    a.execute("tool.set operandi.bendBox off");
    assert_eq!(a.editor.live_tool_label(), None);
}
