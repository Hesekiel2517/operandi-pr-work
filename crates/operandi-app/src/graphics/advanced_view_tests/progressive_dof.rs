use super::*;
use operandi_core::{Mesh, Transform, camera_light::CameraSettings};

fn scene(app: &mut Operandi) -> u64 {
    for (x_slope, depth) in [(-0.16, 0.55), (0., 2.), (0.16, 8.)] {
        let point = |x: f64, y: f64| DVec3::new((x_slope + x) * depth, y * depth, -depth);
        let points = vec![point(-0.035, -0.06), point(0.035, -0.06), point(0.01, 0.06)];
        app.run(Command::NewMesh);
        app.editor.scene.active_mut().unwrap().mesh = Mesh {
            vertices: points,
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
    }
    app.editor.scene.select_item(None);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    set(app, "advancedDetail", "Simple");
    set(app, "advancedDither", "Off");
    set(app, "advancedDisplay", "{Without Wireframe and Widgets}");
    app.editor
        .scene
        .add_camera(
            CameraSettings {
                focal_length: 0.065,
                focus_distance: 2.,
                ..Default::default()
            },
            Transform::default(),
        )
        .unwrap()
}

fn lens(app: &mut Operandi, camera: u64) -> &mut CameraSettings {
    app.editor
        .scene
        .item_mut(camera)
        .unwrap()
        .camera
        .as_mut()
        .unwrap()
}

fn converge(app: &mut Operandi, ctx: &Context, size: Vec2) -> image::RgbaImage {
    let frames = crate::gpu::DOF_FRAMES;
    for _ in 0..=frames {
        progressive_frame(app, ctx, size);
    }
    assert_eq!(progressive_frame(app, ctx, size), frames);
    progressive_picture(app)
}

fn partial_coverage(picture: &image::RgbaImage, region: u32) -> usize {
    picture
        .enumerate_pixels()
        .filter(|(x, _, p)| {
            let central = x.abs_diff(picture.width() / 2) < picture.width() / 10;
            let region_matches = match region {
                0 => !central && *x < picture.width() / 2,
                1 => central,
                _ => !central && *x >= picture.width() / 2,
            };
            region_matches && p[3] > 0 && p[3] < 255
        })
        .count()
}

#[test]
fn advanced_progressive_dof_uses_the_camera_lens_and_resets_on_changes() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Progressive depth of field needs a graphics adapter");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let camera = scene(&mut app);
    let size = vec2(920., 620.);
    set(&mut app, "advancedSurfaceAa", "Off");
    set(&mut app, "advancedProgressiveDof", "true");
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    app.pick_camera_view(crate::view::camera_view_menu::CameraPick::Item(camera));
    for _ in 0..3 {
        assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    }
    let pinhole = progressive_picture(&app);

    lens(&mut app, camera).dof.enable = true;
    lens(&mut app, camera).dof.f_stop = 1.;
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    let blurred = converge(&mut app, &ctx, size);
    if let Some(folder) = std::env::var_os("OPERANDI_PROGRESSIVE_DOF_CAPTURE_DIR") {
        let folder = std::path::Path::new(&folder);
        pinhole
            .save(folder.join("progressive-dof-off.png"))
            .unwrap();
        blurred.save(folder.join("progressive-dof-f1.png")).unwrap();
    }
    for third in [0, 2] {
        assert!(
            partial_coverage(&blurred, third) > 2 * partial_coverage(&pinhole, third),
            "expected aperture blur in region {third}"
        );
    }
    assert_eq!(partial_coverage(&blurred, 1), partial_coverage(&pinhole, 1));
    set(&mut app, "advancedProgressiveAa", "16");
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    let both = converge(&mut app, &ctx, size);
    assert!(partial_coverage(&both, 1) > partial_coverage(&blurred, 1));
    set(&mut app, "advancedProgressiveAa", "1");
    lens(&mut app, camera).dof.f_stop = 16.;
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    let stopped_down = converge(&mut app, &ctx, size);
    assert!(partial_coverage(&blurred, 0) > 2 * partial_coverage(&stopped_down, 0));
    lens(&mut app, camera).focus_distance = 0.55;
    assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    assert_eq!(progressive_frame(&mut app, &ctx, size), 1);
    lens(&mut app, camera).projection = operandi_core::camera_light::Projection::Orthographic;
    for _ in 0..3 {
        assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    }
    app.leave_camera_view();
    lens(&mut app, camera).projection = operandi_core::camera_light::Projection::Perspective;
    for _ in 0..3 {
        assert_eq!(progressive_frame(&mut app, &ctx, size), 0);
    }
}
