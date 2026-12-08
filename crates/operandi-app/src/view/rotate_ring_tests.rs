//! #156 (Leo, 2026-11-29): the Rotate handle's rings are closed, and while
//! one is dragged the rings turn with the rotation; between drags they
//! show the frame the next drag turns about.
use crate::tests::{box_app, draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1200., 800.);

fn rotate_app(ctx: &Context) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.activate(Tool::Rotate);
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

#[test]
fn rotate_rings_are_closed() {
    let ctx = Context::default();
    let a = rotate_app(&ctx);
    for axis in 0..3 {
        let ring = a.rotation_ring(axis, a.viewport_rect);
        assert!(ring.len() > 40, "axis {axis}");
        let (first, last) = (ring[0], *ring.last().unwrap());
        assert!(
            first.distance(last) < 0.5,
            "axis {axis}: {first:?} {last:?}"
        );
    }
}

#[test]
fn the_rings_turn_with_a_ring_drag_and_settle_after_it() {
    let ctx = Context::default();
    let mut a = rotate_app(&ctx);
    let r = a.viewport_rect;
    // Top view: the Y ring faces the viewer as a circle; a point a
    // sixteenth of the way round is clear of the X and Z rings' lines.
    let at = a.rotation_ring(1, r)[6];
    assert_eq!(a.handle_hit(at, r), Some(1), "on the Y ring");
    let x_before = a.rotation_ring(0, r);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    for step in 1..=4 {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(at + vec2(10., -10.) * step as f32)],
        );
    }
    let turned = a.editor.session.live.as_ref().unwrap().params.delta;
    assert!(turned.y.abs() > 1., "the drag turned about Y: {turned}");
    assert_ne!(a.ring_drag_turn(), glam::DMat3::IDENTITY);
    let x_during = a.rotation_ring(0, r);
    let moved = x_before
        .iter()
        .zip(&x_during)
        .map(|(p, q)| p.distance(*q))
        .fold(0f32, f32::max);
    assert!(moved > 5., "the X ring turned with the drag: {moved}");
    // The Y ring itself stays where it is.
    let y_during = a.rotation_ring(1, r);
    assert!(y_during[0].distance(*y_during.last().unwrap()) < 0.5);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(at + vec2(40., -40.), false, Modifiers::NONE)],
    );
    assert_eq!(a.ring_drag_turn(), glam::DMat3::IDENTITY);
    assert_eq!(
        a.rotation_ring(0, r),
        x_before,
        "back to the frame after the drag"
    );
}
