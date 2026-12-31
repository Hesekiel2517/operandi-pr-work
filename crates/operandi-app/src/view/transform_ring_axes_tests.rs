//! GitHub #2281: under Local the Transform tool turns components about the
//! world's axes, as Rotate does (AFS-01, AFS-12), so its rings lie on those
//! axes too. They used to lie on the polygon's own axes, and a drag on one
//! turned the polygon another way than the ring showed. The arrows and
//! boxes stay on the polygon's axes.
use crate::tests::{draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);
/// The Transform tool's first ring (the arrows are 0 to 2).
const FIRST_RING: usize = 3;

/// A 1 m cube tilted in its mesh, its walls facing `outward` (before the
/// tilt) selected in that order, with `tool` on under Local.
fn app(ctx: &Context, outward: &[DVec3], symmetry: Symmetry, tool: Tool) -> Operandi {
    theme::install(ctx);
    let tilt = glam::DQuat::from_euler(glam::EulerRot::XYZ, 0.5, 0.3, 0.2);
    let mut cube = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap();
    let walls: Vec<u32> = outward
        .iter()
        .map(|out| {
            (0..cube.faces.len())
                .find(|&f| cube.normal(f).normalize().distance(*out) < 1e-9)
                .unwrap() as u32
        })
        .collect();
    for v in cube.vertices.iter_mut() {
        *v = tilt * *v;
    }
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = cube.into();
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 6.;
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = walls.into_iter().collect();
    assert!(a.run_ok(Command::ActionContext(ActionContext::LOCAL)));
    assert!(a.run_ok(Command::Symmetry(symmetry)), "{}", a.status);
    a.activate(tool);
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

/// The corners of the polygon the handle sits on.
fn under_handle(a: &Operandi) -> Vec<usize> {
    let center = a.editor.handle_frame().unwrap().center;
    let mesh = &a.editor.scene.active().unwrap().mesh;
    let corners = |f: usize| mesh.faces[f].vertices.iter().map(|&v| v as usize);
    let middle = |f: usize| corners(f).map(|v| mesh.vertices[v]).sum::<DVec3>() / 4.;
    let nearest = (0..mesh.faces.len())
        .min_by(|&f, &g| {
            let far = |f| middle(f).distance(center);
            far(f).total_cmp(&far(g))
        })
        .unwrap();
    corners(nearest).collect()
}

/// The rotation from `before` to `after` of a flat piece, as its axis and
/// angle in degrees.
fn rotation(before: &[DVec3], after: &[DVec3], piece: &[usize]) -> (DVec3, f64) {
    let frame = |all: &[DVec3]| {
        let x = (all[piece[1]] - all[piece[0]]).normalize();
        let z = x.cross(all[piece[2]] - all[piece[1]]).normalize();
        glam::DMat3::from_cols(x, z.cross(x), z)
    };
    let turn = glam::DQuat::from_mat3(&(frame(after) * frame(before).transpose()));
    let (axis, angle) = turn.to_axis_angle();
    (axis, angle.to_degrees())
}

/// Drags ring `axis` a little way along the circle on screen and checks
/// that the polygon under the handle turned about that ring's own axis.
fn drag_turns_about_the_ring(a: &mut Operandi, ctx: &Context, axis: usize) {
    let r = a.viewport_rect;
    let ring = a.ring_frame(axis, r).unwrap();
    let normal = ring.u.cross(ring.v).normalize();
    let piece = under_handle(a);
    let points = a.rotation_ring(axis, r);
    let at = *points
        .iter()
        .find(|&&p| a.handle_hit(p, r) == Some(FIRST_RING + axis))
        .expect("the ring can be pressed");
    let centre = a.camera.project(ring.center, r).unwrap().0;
    let out = (at - centre).normalized();
    let along = vec2(-out.y, out.x) * 30.;
    let before = a.editor.scene.active().unwrap().mesh.vertices.to_vec();
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    for step in 1..=4 {
        let p = at + along * (step as f32 / 4.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    let end = pointer(at + along, false, Modifiers::NONE);
    draw(a, ctx, SIZE, vec![end]);
    let after = a.editor.scene.active().unwrap().mesh.vertices.to_vec();
    let (about, angle) = rotation(&before, &after, &piece);
    assert!(angle > 1., "ring {axis} turned it: {angle} ({})", a.status);
    assert!(
        about.dot(normal).abs() > 1. - 1e-6,
        "ring {axis} lies square to {normal}, the polygon turned about {about}"
    );
}

#[test]
fn one_tilted_polygon_shows_the_worlds_rings_and_its_own_arrows() {
    let ctx = Context::default();
    let a = app(&ctx, &[DVec3::Z], Symmetry::OFF, Tool::Transform);
    let own = a.editor.handle_frame().unwrap().basis;
    let mut tilted = false;
    for (k, world) in DVec3::AXES.into_iter().enumerate() {
        assert!(a.ring_axis(k).distance(world) < 1e-9, "ring {k}");
        assert!(a.handle_axis(k).distance(own.col(k)) < 1e-9, "arrow {k}");
        tilted |= own.col(k).dot(world).abs() < 0.99;
    }
    assert!(tilted, "the polygon's own axes are not the world's");
}

#[test]
fn each_ring_turns_a_tilted_polygon_about_itself() {
    let ctx = Context::default();
    for axis in 0..3 {
        let mut a = app(&ctx, &[DVec3::Z], Symmetry::OFF, Tool::Transform);
        drag_turns_about_the_ring(&mut a, &ctx, axis);
    }
}

/// AFS-12: with several pieces the handle sits on the last, whose turn is
/// its own; Transform's rings are Rotate's.
#[test]
fn several_pieces_and_symmetry_show_the_same_rings_as_rotate() {
    let ctx = Context::default();
    for (walls, symmetry) in [
        (vec![DVec3::Z, DVec3::X], Symmetry::OFF),
        (vec![DVec3::X, -DVec3::X], Symmetry::OFF),
        (vec![DVec3::X, -DVec3::X], Symmetry::x()),
    ] {
        let rotate = app(&ctx, &walls, symmetry, Tool::Rotate);
        let transform = app(&ctx, &walls, symmetry, Tool::Transform);
        for k in 0..3 {
            let (one, other) = (rotate.ring_axis(k), transform.ring_axis(k));
            assert!(one.distance(other) < 1e-9, "{walls:?} ring {k}");
            assert_eq!(rotate.ring_turn_sign(one), transform.ring_turn_sign(other));
        }
    }
}

/// Every other Action Center turns about the handle's own axes, and its
/// rings stay there.
#[test]
fn rings_stay_with_the_arrows_where_the_turn_follows_them() {
    let ctx = Context::default();
    let mut a = app(&ctx, &[DVec3::Z], Symmetry::OFF, Tool::Transform);
    a.run(Command::Drop);
    assert!(a.run_ok(Command::ActionContext(ActionContext::default())));
    a.activate(Tool::Transform);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.editor.handle_ring_axes(), None);
    for k in 0..3 {
        assert_eq!(a.ring_axis(k), a.handle_axis(k));
    }
}
