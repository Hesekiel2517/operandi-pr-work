use super::*;

#[test]
fn advanced_wireframe_aa_modes_change_strokes_independently_of_fill() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Wireframe anti-aliasing needs a graphics adapter");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    app.run(Command::NewMesh);
    app.editor.scene.active_mut().unwrap().mesh = operandi_core::Mesh {
        vertices: vec![
            DVec3::new(-0.8, -0.7, 0.),
            DVec3::new(0.97, 0.17, 0.),
            DVec3::new(0.3, 0.77, 0.),
        ],
        faces: vec![operandi_core::mesh::Face {
            vertices: vec![0, 1, 2],
            material: "Default".into(),
            uv: None,
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    }
    .into();
    app.editor.scene.select_item(None);
    let settings = &mut app.display.settings;
    settings.active.style = Style::Wireframe;
    settings.active.overlay = view_display::Overlay::Uniform;
    settings.active.opacity = 100;
    settings.inactive = settings.active;
    settings.inactive.style = Style::Advanced;
    settings.drawing.inactive_same_as_active = false;
    settings.drawing.grid = false;
    app.camera.view = View::Front;
    app.frame(false);

    let system = picture(&mut app, &ctx);
    set(&mut app, "advancedWireframeAa", "Off");
    let off = picture(&mut app, &ctx);
    set(&mut app, "advancedWireframeAa", "Full");
    let full = picture(&mut app, &ctx);
    let partial =
        |image: &image::RgbaImage| image.pixels().filter(|p| p[3] > 0 && p[3] < 255).count();
    assert!(partial(&full) > partial(&off));
    assert_ne!(full, system);

    set(&mut app, "advancedSurfaceAa", "Off");
    let full_single = picture(&mut app, &ctx);
    set(&mut app, "advancedWireframeAa", "Off");
    let off_single = picture(&mut app, &ctx);
    assert!(partial(&full_single) > partial(&off_single));
    set(&mut app, "advancedWireframeAa", "Full");

    app.display.settings.active.style = Style::Advanced;
    set(
        &mut app,
        "advancedDisplay",
        "{Without Wireframe and Widgets}",
    );
    let fill = picture(&mut app, &ctx);
    set(&mut app, "advancedWireframeAa", "Off");
    assert_eq!(picture(&mut app, &ctx), fill);
}
