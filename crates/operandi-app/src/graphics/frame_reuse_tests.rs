//! GitHub #510, read back from the graphics card: a view whose inputs
//! haven't changed shows the picture it holds instead of drawing it again
//! (frame_key.rs), and draws again the moment something in it changes.
use crate::tests::draw;
use crate::*;

/// A cube in a perspective view, drawn until the view has settled.
fn settled(state: egui_wgpu::RenderState, ctx: &Context, size: Vec2) -> Operandi {
    crate::theme::install(ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(glam::DVec3::ZERO, glam::DVec3::ONE)
            .unwrap()
            .into();
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    for _ in 0..4 {
        let _ = draw(&mut a, ctx, size, vec![]);
    }
    a
}
fn picture(a: &Operandi) -> Vec<u8> {
    a.viewport_gpu.as_ref().unwrap().read_views().remove(0).2
}
fn reused(a: &Operandi) -> u64 {
    a.viewport_gpu.as_ref().unwrap().reused_draws()
}

#[test]
fn a_pointer_moving_outside_the_view_draws_nothing_again() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let size = vec2(900., 600.);
    let ctx = Context::default();
    let mut a = settled(state, &ctx, size);
    let before = picture(&a);
    let held = reused(&a);
    // Along the window's top edge: the menu bar, never the 3D view.
    assert!(!a.viewport_rect.contains(pos2(40., 3.)));
    for x in [40., 60., 80.] {
        let _ = draw(&mut a, &ctx, size, vec![Event::PointerMoved(pos2(x, 3.))]);
    }
    assert_eq!(reused(&a), held + 3, "each frame showed the held picture");
    assert_eq!(picture(&a), before, "and it is the same picture");
}

#[test]
fn a_change_in_the_view_draws_again() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let size = vec2(900., 600.);
    let ctx = Context::default();
    let mut a = settled(state, &ctx, size);
    let before = picture(&a);
    // The view pulls back: the cube draws smaller.
    a.camera.distance *= 2.;
    let held = reused(&a);
    let _ = draw(&mut a, &ctx, size, vec![]);
    assert_eq!(reused(&a), held, "a moved camera draws");
    assert_ne!(picture(&a), before);
    // A selection draws too.
    let pulled_back = picture(&a);
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = (0..6).collect();
    let held = reused(&a);
    let _ = draw(&mut a, &ctx, size, vec![]);
    assert_eq!(reused(&a), held, "a new selection draws");
    assert_ne!(picture(&a), pulled_back);
}
