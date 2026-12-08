//! GitHub #42: dragging out a Sphere's, Cylinder's, Cone's, Ellipsoid's,
//! Torus's or Capsule's radii shows their footprint as a shaded circle on
//! the construction plane, from the first move until the release. These
//! drive real frames, the way the pointer does.
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::shapes::ShapeKind;

const SIZE: Vec2 = vec2(1440., 900.);

fn setup(arm: impl FnOnce(&mut Operandi)) -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.execute("layout.restore Model");
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    arm(&mut a);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// Presses at the view's centre and drags out `by` with `modifiers`; checks
/// the footprint mid-drag, then releases. Returns (mid-drag footprint,
/// shown after the release).
fn drag(
    a: &mut Operandi,
    ctx: &Context,
    by: Vec2,
    modifiers: Modifiers,
) -> (Option<crate::radius_feedback::RadiusFeedback>, bool) {
    let from = a.viewport_rect.center();
    let to = from + by;
    let moved = |p: Pos2| Event::PointerMoved(p);
    for events in [
        vec![moved(from)],
        vec![pointer(from, true, modifiers)],
        vec![moved(from + by / 2.)],
        vec![moved(to)],
    ] {
        draw(a, ctx, SIZE, events);
    }
    let during = a.radius_drag_shown();
    draw(a, ctx, SIZE, vec![pointer(to, false, modifiers)]);
    draw(a, ctx, SIZE, vec![]);
    (during, a.radius_drag_shown().is_some())
}

/// The in-plane radii (largest, smallest) of a footprint.
fn in_plane(f: &crate::radius_feedback::RadiusFeedback) -> (f64, f64) {
    let mut r = [f.radius.x, f.radius.y, f.radius.z];
    r.sort_by(f64::total_cmp);
    assert_eq!(r[0], 0., "flat on the plane: {f:?}");
    (r[2], r[1])
}

fn shows_while_dragging(name: &str, arm: impl FnOnce(&mut Operandi)) {
    let (mut a, ctx) = setup(arm);
    let (during, after) = drag(&mut a, &ctx, vec2(80., 60.), Modifiers::NONE);
    let f = during.unwrap_or_else(|| panic!("{name}: no footprint mid-drag ({})", a.status));
    let (big, small) = in_plane(&f);
    assert!(big > 0. && small > 0., "{name}: {f:?}");
    assert!(!after, "{name}: the footprint goes with the release");
}

#[test]
fn sphere_shows_its_footprint_while_dragging() {
    shows_while_dragging("Sphere", |a| a.activate(Tool::Sphere));
}

#[test]
fn cylinder_shows_its_footprint_while_dragging() {
    shows_while_dragging("Cylinder", |a| a.activate(Tool::Cylinder));
}

#[test]
fn cone_ellipsoid_torus_capsule_show_their_footprint_while_dragging() {
    shows_while_dragging("Cone", |a| a.run(Command::ArmCone));
    shows_while_dragging("Ellipsoid", |a| a.run(Command::ArmEllipsoid));
    shows_while_dragging("Torus", |a| a.run(Command::ArmShape(ShapeKind::Torus)));
    shows_while_dragging("Capsule", |a| a.run(Command::ArmShape(ShapeKind::Capsule)));
}

/// With Ctrl the Cone and Ellipsoid grow round: the footprint is a circle
/// whose radius is the drag's distance on the plane. (A Ctrl press doesn't
/// draw a Torus or Capsule; the viewport blocks it.)
#[test]
fn ctrl_drag_shows_a_round_footprint() {
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    for (name, arm) in [
        ("Cone", Command::ArmCone),
        ("Ellipsoid", Command::ArmEllipsoid),
    ] {
        let (mut a, ctx) = setup(|a| a.run(arm));
        let (during, _) = drag(&mut a, &ctx, vec2(80., 20.), ctrl);
        let f = during.unwrap_or_else(|| panic!("{name}: no footprint"));
        let (big, small) = in_plane(&f);
        assert!((big - small).abs() < 1e-9 && big > 0., "{name}: {f:?}");
    }
}

/// The outline lies on the plane, around the centre, at the radii.
#[test]
fn the_outline_is_an_ellipse_on_the_plane() {
    let f = crate::radius_feedback::RadiusFeedback {
        anchor: DVec3::new(1., 0., 2.),
        center: DVec3::new(1., 0., 2.),
        radius: DVec3::new(2., 0., 1.),
    };
    let points = f.outline();
    assert!(points.len() >= 32);
    for p in &points {
        assert_eq!(p.y, 0., "on the plane");
        let (u, v) = ((p.x - 1.) / 2., (p.z - 2.) / 1.);
        assert!((u * u + v * v - 1.).abs() < 1e-9, "on the ellipse: {p}");
    }
}

/// No drag, no footprint: a stale one from an earlier drag isn't drawn.
#[test]
fn nothing_shows_without_a_drag() {
    let (mut a, _) = setup(|a| a.activate(Tool::Sphere));
    a.note_radius_drag(crate::radius_feedback::RadiusFeedback::round(
        DVec3::ZERO,
        1.,
        1,
    ));
    assert!(a.radius_drag_shown().is_none());
}
