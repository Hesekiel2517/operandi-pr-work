use super::*;

#[test]
fn advanced_surface_aa_uses_per_view_samples_and_preserves_resident_geometry() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Advanced anti-aliasing needs a graphics adapter");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let hardware = app.viewport_gpu.as_ref().unwrap().sample_count();
    sample_scene(&mut app);
    set(
        &mut app,
        "advancedDisplay",
        "{Without Wireframe and Widgets}",
    );
    set(&mut app, "advancedDither", "Off");
    set(&mut app, "advancedSurfaceAa", "Off");
    let off = picture(&mut app, &ctx);
    let mesh_bytes = app.viewport_gpu.as_ref().unwrap().held_bytes();
    assert_eq!(app.viewport_gpu.as_ref().unwrap().view_sample_count(0), 1);

    set(&mut app, "advancedSurfaceAa", "MSAA");
    assert_eq!(picture(&mut app, &ctx), off);
    set(&mut app, "advancedMultisampleCount", "4x");
    let sampled = picture(&mut app, &ctx);
    assert_eq!(
        app.viewport_gpu.as_ref().unwrap().view_sample_count(0),
        hardware
    );
    let fractional =
        |picture: &image::RgbaImage| picture.pixels().filter(|p| p[3] > 0 && p[3] < 255).count();
    if hardware > 1 {
        assert!(fractional(&sampled) > fractional(&off));
    } else {
        assert_eq!(sampled, off);
    }

    set(&mut app, "advancedAmbientOcclusion", "Hybrid");
    app.split_view();
    let other = app.active_view;
    assert_ne!(other, 0);
    set(&mut app, "advancedSurfaceAa", "Off");
    let _ = picture(&mut app, &ctx);
    let gpu = app.viewport_gpu.as_ref().unwrap();
    assert_eq!(gpu.view_sample_count(0), hardware);
    assert_eq!(gpu.view_sample_count(other), 1);
    assert!(gpu.screen_effect_bytes() > 0);
    assert_eq!(gpu.held_bytes(), mesh_bytes);
}
