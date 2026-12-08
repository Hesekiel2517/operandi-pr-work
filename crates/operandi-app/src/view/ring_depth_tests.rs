//! GitHub #392: rotate rings drawn with depth, an angle marker while a
//! ring is dragged, and Transform's plane circles outside its rings.
use crate::tests::{box_app, draw, pointer};
use crate::viewport::ring_depth::nearness;
use crate::*;

const SIZE: Vec2 = vec2(1200., 800.);

fn tool_app(ctx: &Context, tool: Tool) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.activate(tool);
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

#[test]
fn nearness_runs_from_the_far_side_to_the_near_side() {
    assert_eq!(nearness(9., 10., 1.), 1.);
    assert_eq!(nearness(10., 10., 1.), 0.5);
    assert_eq!(nearness(11., 10., 1.), 0.);
    assert_eq!(nearness(20., 10., 1.), 0., "clamped");
    assert_eq!(nearness(10., 10., 0.), 0.5, "no radius");
}

#[test]
fn a_tilted_ring_has_a_near_half_and_a_far_half() {
    let ctx = Context::default();
    let mut a = tool_app(&ctx, Tool::Rotate);
    a.camera.view = View::Perspective;
    a.camera.yaw = 0.6;
    a.camera.pitch = 0.5;
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    for axis in [0, 2] {
        let pieces = a.ring_pieces(axis, r);
        assert!(pieces.len() > 40, "axis {axis}");
        let near = pieces.iter().map(|p| p.1).fold(0f32, f32::max);
        let far = pieces.iter().map(|p| p.1).fold(1f32, f32::min);
        assert!(near > 0.8 && far < 0.2, "axis {axis}: {far}..{near}");
    }
}

#[test]
fn the_marker_shows_only_while_a_ring_is_dragged_and_turns_with_it() {
    let ctx = Context::default();
    let mut a = tool_app(&ctx, Tool::Rotate);
    let r = a.viewport_rect;
    assert_eq!(a.dragged_ring(), None, "no marker at rest");
    let at = a.rotation_ring(1, r)[6];
    assert_eq!(a.handle_hit(at, r), Some(1), "on the Y ring");
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(at + vec2(10., -10.))],
    );
    assert_eq!(a.dragged_ring(), Some(1));
    let early = a.ring_marker(1, r);
    assert!(early.len() > 2);
    for step in 2..=5 {
        let p = at + vec2(10., -10.) * step as f32;
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    let later = a.ring_marker(1, r);
    assert!(
        early[0].distance(later[0]) > 5.,
        "the marker travels round: {:?} -> {:?}",
        early[0],
        later[0]
    );
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(at + vec2(50., -50.), false, Modifiers::NONE)],
    );
    assert_eq!(a.dragged_ring(), None, "gone after the drag");
}

#[test]
fn transform_plane_circles_sit_outside_its_rings() {
    let ctx = Context::default();
    let mut a = tool_app(&ctx, Tool::Transform);
    a.camera.view = View::Perspective;
    a.camera.yaw = 0.5;
    a.camera.pitch = 0.4;
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let base = crate::viewport::plane_handles::PLANE_HANDLE_BASE;
    let mut seen = 0;
    for id in base..base + 3 {
        let Some(circle) = a.plane_ellipse(id, r) else {
            continue;
        };
        seen += 1;
        let reach = circle.u.length().max(circle.v.length());
        for axis in 0..3 {
            let ring = a.rotation_ring(axis, r);
            let closest = ring
                .windows(2)
                .map(|s| crate::input::segment_distance(circle.center, s[0], s[1]))
                .fold(f32::MAX, f32::min);
            assert!(
                closest > reach,
                "circle {id} touches ring {axis}: {closest} <= {reach}"
            );
        }
    }
    assert!(seen >= 2, "the circles show");
}
