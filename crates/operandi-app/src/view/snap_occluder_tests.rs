//! What a handle drag moves doesn't hide snap targets behind it (the
//! tester, 2026-11-30).
use crate::snapping::{SnappingPreferences, Targets};
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// The tester (2026-11-30): the mesh being moved stopped a snap onto a
/// point behind it. A big cube in front of a small one, the big one moved
/// in Item mode: the small cube's corner, hidden behind it, is the target.
#[test]
fn the_moving_mesh_doesnt_hide_snap_targets_behind_it() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let behind = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0.2, 0.2, -3.), DVec3::ONE)
            .unwrap()
            .into();
    a.run(Command::NewMesh);
    let front = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(2.))
            .unwrap()
            .into();
    assert_ne!(behind, front);
    a.camera.view = View::Front;
    a.camera.target = DVec3::ZERO;
    a.camera.distance = 8.;
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(Some(front)));
    draw(&mut a, &ctx, SIZE, vec![]);
    a.activate(Tool::Move);
    a.snapping = SnappingPreferences {
        enabled: true,
        global: Targets {
            vertex: true,
            grid: false,
            ..Targets::NONE
        },
        component: Targets {
            vertex: true,
            grid: false,
            ..Targets::NONE
        },
        ..Default::default()
    };
    draw(&mut a, &ctx, SIZE, vec![]);
    // The small cube's front corner: inside the big cube's outline, behind it.
    let corner = DVec3::new(0.7, 0.7, -2.5);
    let r = a.viewport_rect;
    let on = a.camera.project(corner, r).unwrap().0;
    let at = on + vec2(30., 25.);
    let left = |pos: Pos2, pressed: bool| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![left(at, true)]);
    for step in 1..=6 {
        let p = at + (on - at) * (step as f32 / 6.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    let marker = a.snap_marker;
    draw(&mut a, &ctx, SIZE, vec![left(on, false)]);
    let (point, snapped) = marker.expect("a snap target shown");
    assert!(
        snapped && point.distance(corner) < 1e-6,
        "{point} vs {corner}"
    );
}
