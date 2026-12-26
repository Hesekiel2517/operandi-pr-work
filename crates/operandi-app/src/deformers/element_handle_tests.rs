//! Element Move's Position rows and its handle (EMV-31..37), through real
//! pointer events and the panel's own fields.
use super::tweak_tests::{SIZE, drag, grid_app, metres_per_pixel, point, screen, world_point};
use crate::tests::{draw, pointer};
use crate::*;

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
}

fn shown(a: &Operandi) -> DVec3 {
    let p = <live_fields::LiveFields as tool_fields::ToolFields>::params(a);
    p.unwrap().params.delta
}

/// Types into Position, as the panel publishes a field.
fn type_position(a: &mut Operandi, axis: usize, value: f64) {
    use tool_fields::ToolFields;
    let mut p = live_fields::LiveFields::params(a).unwrap();
    p.params.delta[axis] = value;
    live_fields::LiveFields::publish(a, p).unwrap();
}

fn handle(a: &Operandi, id: usize) -> Option<(Pos2, Pos2)> {
    let all = a.handles(a.viewport_rect);
    all.into_iter().find(|h| h.0 == id).map(|h| (h.1, h.2))
}

fn at(a: &Operandi, x: i32, y: i32) -> DVec3 {
    world_point(a, point(x, y))
}

/// EMV-31, 32: the row shows the drag, and a typed value is the whole
/// offset of the same element.
#[test]
fn emv32_a_typed_position_is_the_whole_offset() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let from = screen(&a, DVec3::new(1., 1., 0.));
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    let dragged = 40. * metres_per_pixel(&a);
    assert!((shown(&a).x - dragged).abs() < 1e-6);
    type_position(&mut a, 0, 0.3);
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1.3, 1., 0.), 1e-9));
    type_position(&mut a, 1, -0.5);
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1.3, 0.5, 0.), 1e-9));
    assert_eq!(at(&a, 0, 1), DVec3::new(0., 1., 0.));
}

/// EMV-33, 34: a click moves nothing, holds the element and starts Position
/// at 0; with nothing held, typing moves nothing.
#[test]
fn emv33_a_click_holds_another_element_at_zero() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let start = a.editor.scene.clone();
    type_position(&mut a, 0, 1.);
    assert!(a.editor.scene == start);
    assert_eq!(shown(&a), DVec3::ZERO);
    assert!(handle(&a, 0).is_none());

    let from = screen(&a, DVec3::new(1., 1., 0.));
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    let moved = a.editor.scene.clone();
    let other = screen(&a, DVec3::new(-1., -1., 0.));
    click(&mut a, &ctx, other);
    assert!(a.editor.scene == moved);
    assert_eq!(shown(&a), DVec3::ZERO);
    assert_eq!(handle(&a, 0).unwrap().0, other);
    type_position(&mut a, 1, 0.25);
    assert!(at(&a, -1, -1).abs_diff_eq(DVec3::new(-1., -0.75, 0.), 1e-9));
    // One Undo takes the typing back, the next the drag; the click between
    // them isn't a step of its own.
    a.run(Command::Undo);
    assert!(a.editor.scene == moved);
    a.run(Command::Undo);
    assert!(a.editor.scene == start);
}

/// EMV-35: the handle sits on the clicked spot, and in the Center modes in
/// the element's middle.
#[test]
fn emv35_where_the_handle_sits() {
    for (mode, expected) in [
        (operandi_core::TweakMode::Polygon, DVec3::new(0.3, 0.6, 0.)),
        (
            operandi_core::TweakMode::PolygonCenter,
            DVec3::new(0.5, 0.5, 0.),
        ),
    ] {
        let (mut a, ctx) = grid_app(View::Front);
        a.activate(Tool::Tweak);
        let live = a.editor.session.live.as_mut().unwrap();
        live.params.tweak_options.mode = mode;
        let spot = screen(&a, DVec3::new(0.3, 0.6, 0.));
        click(&mut a, &ctx, spot);
        let (origin, _) = handle(&a, 0).unwrap();
        assert!(origin.distance(screen(&a, expected)) < 0.01, "{mode:?}");
    }
}

/// EMV-36: an arrow moves along its axis only, the middle box freely; both
/// add to the same Position.
#[test]
fn emv36_the_arrows_and_the_box() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(1., 1., 0.));
    click(&mut a, &ctx, spot);
    let px = metres_per_pixel(&a);
    let (origin, tip) = handle(&a, 0).unwrap();
    let grip = origin + (tip - origin) * 0.8;
    drag(&mut a, &ctx, grip, grip + vec2(30., 25.));
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1. + 30. * px, 1., 0.), 1e-6));
    let (middle, _) = handle(&a, FREE_HANDLE).unwrap();
    drag(&mut a, &ctx, middle, middle + vec2(10., -20.));
    let offset = DVec3::new(40. * px, 20. * px, 0.);
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1., 1., 0.) + offset, 1e-6));
    assert!(shown(&a).abs_diff_eq(offset, 1e-6));
    assert_eq!(at(&a, 0, 1), DVec3::new(0., 1., 0.));
}

/// EMV-37: Center Handle off takes away the middle box alone.
#[test]
fn emv37_center_handle() {
    let (mut a, ctx) = grid_app(View::Perspective);
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(1., 1., 0.));
    click(&mut a, &ctx, spot);
    let ids = |a: &Operandi| -> Vec<usize> {
        let all = a.handles(a.viewport_rect);
        all.iter().map(|h| h.0).collect()
    };
    let on = ids(&a);
    assert!(on.contains(&FREE_HANDLE));
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.tweak_options.center_handle = false;
    a.run(live_fields::configure(Tool::Tweak, p));
    let off: Vec<usize> = on.into_iter().filter(|&h| h != FREE_HANDLE).collect();
    assert_eq!(ids(&a), off);
}

/// New options wait for the next grab: moving the held element on, by
/// number or handle, keeps its weights and the panel's new values.
#[test]
fn options_changed_after_a_grab_are_for_the_next_one() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(1., 1., 0.));
    click(&mut a, &ctx, spot);
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.tweak_options.range = 2.;
    a.run(live_fields::configure(Tool::Tweak, p));
    type_position(&mut a, 0, 0.4);
    let (origin, tip) = handle(&a, 1).unwrap();
    let grip = origin + (tip - origin) * 0.8;
    drag(&mut a, &ctx, grip, grip - vec2(0., 30.));
    assert!((at(&a, 1, 1).x - 1.4).abs() < 1e-9);
    assert_eq!(at(&a, 0, 1), DVec3::new(0., 1., 0.));
    assert_eq!(a.tweak_options().range, 2.);
}

/// EMV-40: an unselected element is held and shows its handle, but neither
/// a drag nor a typed Position moves it.
#[test]
fn emv40_an_unselected_element_is_held_but_stays() {
    let (mut a, ctx) = grid_app(View::Front);
    a.run(Command::Mode(Mode::Vertex));
    a.editor.scene.selection.vertices = vec![point(-2, -2)].into();
    a.activate(Tool::Tweak);
    let start = a.editor.scene.clone();
    let from = screen(&a, DVec3::new(1., 1., 0.));
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    assert!(a.editor.scene == start);
    assert!(handle(&a, 0).is_some());
    let mut p = a.editor.held_element_params().unwrap();
    p.delta.x = 1.;
    assert!(a.editor.dispatch(Command::AdjustTransformStep(p)).is_err());
    assert!(a.editor.scene == start);
}
