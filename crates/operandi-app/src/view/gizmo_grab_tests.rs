//! Every part of the transform gizmo grabs a handle (the tester,
//! 2026-11-30): no dead spots along arrows and rings.
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A 1 m cube seen from the front, all of it selected, `tool` on.
fn app(ctx: &Context, tool: Tool) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
            .unwrap()
            .into();
    a.camera.view = View::Front;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 6.;
    a.run(Command::Mode(Mode::Polygon));
    let n = a.editor.scene.active().unwrap().mesh.faces.len() as u32;
    a.editor.scene.selection.faces = (0..n).collect();
    draw(&mut a, ctx, SIZE, vec![]);
    a.activate(tool);
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

/// The tester (2026-11-30): a handle's line was much harder to grab than
/// its arrowhead, and a missed press went to the geometry under it. Along
/// every Move arrow, ring and Scale handle of the four tools, a press
/// grabs a handle (Transform's arrows only grabbed near their tips).
#[test]
fn every_part_of_the_gizmo_grabs() {
    for tool in [Tool::Move, Tool::Rotate, Tool::Scale, Tool::Transform] {
        let ctx = Context::default();
        let mut a = app(&ctx, tool);
        a.camera.view = View::Perspective;
        a.camera.yaw = 0.7;
        a.camera.pitch = 0.4;
        a.camera.distance = 4.;
        draw(&mut a, &ctx, SIZE, vec![]);
        let r = a.viewport_rect;
        for (id, from, to, label) in a.handles(r) {
            let rings = tool == Tool::Rotate || (tool == Tool::Transform && (3..6).contains(&id));
            let samples: Vec<Pos2> = if rings {
                a.rotation_ring(id % 3, r).into_iter().step_by(4).collect()
            } else if id == 11 {
                vec![to]
            } else {
                (1..=10).map(|k| from.lerp(to, k as f32 / 10.)).collect()
            };
            for p in samples {
                // Close to the centre the centre handle wins, as it should.
                if p.distance(from) < 8. && !rings {
                    continue;
                }
                assert!(
                    a.handle_hit(p, r).is_some(),
                    "{tool:?} {label}: nothing grabbed at {p:?}"
                );
            }
        }
    }
}
