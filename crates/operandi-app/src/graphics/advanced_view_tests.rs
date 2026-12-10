//! Advanced settings through the command, layout, and offscreen drawing paths.
use crate::view::advanced_view::{
    Anisotropic, CurvatureDisplay, CurvatureMode, Detail, DisplayOverride, Dither, Lighting,
    Options, ShadowResolution,
};
use crate::view_display::Style;
use crate::*;

const OPTIONS: &[(&str, &str)] = &[
    ("advancedNormalMaps", "false"),
    ("advancedBumpMaps", "false"),
    ("advancedTextures", "false"),
    ("advancedCurvatureDisplay", "Material"),
    ("advancedCurvatureIntensity", "75"),
    ("advancedCurvatureMode", "{Screen-Space Geometric}"),
    ("advancedDetail", "Basic"),
    ("advancedLighting", "{Scene + Environment}"),
    ("advancedShadowResolution", "Low"),
    ("advancedShadowFilter", "false"),
    ("advancedDither", "Off"),
    ("advancedAnisotropic", "{GPU Max}"),
    ("advancedDisplay", "{Without Wireframe and Widgets}"),
];

fn set(app: &mut Operandi, setting: &str, value: &str) {
    app.execute(&format!("operandi.view3d.{setting} {value}"));
}

#[test]
fn advanced_options_roundtrip_the_layout_and_keep_older_views() {
    let mut app = Operandi::empty();
    app.start_layouts();
    app.display.settings.active.style = Style::Advanced;
    let history = app.editor.history.undo.len();
    for (setting, value) in OPTIONS {
        set(&mut app, setting, value);
        set(&mut app, setting, "?");
        assert_eq!(&app.status, value, "{setting}");
    }
    assert_eq!(app.editor.history.undo.len(), history);
    let expected = Options {
        normal_maps: false,
        bump_maps: false,
        textures: false,
        detail: Detail::Basic,
        lighting: Some(Lighting::SceneEnvironment),
        shadow_resolution: ShadowResolution::Low,
        shadow_filter: false,
        dither: Dither::Off,
        anisotropic: Anisotropic::GpuMax,
        display_override: DisplayOverride::NoWidgets,
        curvature_display: CurvatureDisplay::Material,
        curvature_mode: CurvatureMode::Geometric,
        curvature_intensity: 75,
    };
    assert_eq!(app.display.settings.drawing.advanced, expected);
    set(&mut app, "advancedShadowResolution", "99");
    assert!(app.status.contains("Unknown Shadow Resolution"));
    assert_eq!(app.display.settings.drawing.advanced, expected);
    app.split_view();
    let other_view = app.active_view;
    set(&mut app, "advancedDetail", "Simple");
    app.activate_view(0);
    assert_eq!(app.display.settings.drawing.advanced, expected);
    app.persist_layout_file();
    let mut reopened = Operandi::empty();
    reopened.environment = app.environment.clone();
    reopened.start_layouts();
    assert_eq!(reopened.display.settings.drawing.advanced, expected);
    assert_eq!(reopened.display.settings.active.style, Style::Advanced);
    reopened.activate_view(other_view);
    assert_eq!(
        reopened.display.settings.drawing.advanced.detail,
        Detail::Simple
    );
    let mut old = serde_json::to_value(app.display.settings).unwrap();
    old["drawing"].as_object_mut().unwrap().remove("advanced");
    let migrated: view_display::Settings = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(migrated.drawing.advanced, Options::default());
    old["drawing"]["advanced"] = serde_json::json!({ "version": "1", "bump_maps": false });
    let migrated: view_display::Settings = serde_json::from_value(old).unwrap();
    assert!(!migrated.drawing.advanced.bump_maps);
    assert!(migrated.drawing.advanced.normal_maps);
}

#[test]
fn advanced_presets_update_only_the_advanced_settings_of_the_view() {
    let mut app = Operandi::empty();
    app.display.settings.active.style = Style::Advanced;
    let initial = app.display.settings;
    set(&mut app, "advancedPreset", "{Simplified Modelling}");
    let simple = app.display.settings;
    assert_eq!(
        simple.drawing.advanced,
        Options {
            normal_maps: false,
            bump_maps: false,
            detail: Detail::Basic,
            lighting: Some(Lighting::DefaultViewport),
            curvature_display: CurvatureDisplay::Viewport,
            curvature_mode: CurvatureMode::Normals,
            ..Options::default()
        }
    );
    assert!(!simple.drawing.shadows);
    set(&mut app, "advancedPreset", "Quality");
    let quality = app.display.settings;
    assert_eq!(
        quality.drawing.advanced,
        Options {
            lighting: Some(Lighting::DefaultEnvironment),
            ..Options::default()
        }
    );
    assert_eq!(quality.drawing.ambient_intensity, 15);
    assert!(quality.drawing.shadows);
    assert_eq!(quality.active, initial.active);
    assert_eq!(quality.inactive, initial.inactive);
    assert_eq!(quality.drawing.background, initial.drawing.background);
}

#[test]
fn advanced_lighting_sources_choose_the_requested_light_and_ibl() {
    use crate::gpu::KeyLight;
    use operandi_core::camera_light::{LightKind, LightSettings};
    let mut scene = operandi_core::Scene::default();
    let pos = DVec3::new(1., 2., 3.);
    scene
        .add_light(
            LightSettings {
                kind: LightKind::Point,
                ..Default::default()
            },
            operandi_core::Transform {
                translation: pos,
                ..Default::default()
            },
        )
        .unwrap();
    let head = KeyLight::default();
    let point = KeyLight::At(pos.as_vec3().to_array());
    for (mode, key, casts, extra, environment) in [
        (Lighting::DefaultViewport, point, true, true, true),
        (Lighting::Scene, point, true, false, false),
        (Lighting::Environment, KeyLight::None, false, false, true),
        (Lighting::SceneEnvironment, point, true, false, true),
        (Lighting::DefaultEnvironment, head, true, false, true),
    ] {
        assert_eq!(
            crate::display_shading::advanced_lights(&scene, Some(mode), false, head),
            (key, casts, extra)
        );
        assert_eq!(mode.environment(), environment);
    }
    assert_eq!(
        crate::display_shading::advanced_lights(&scene, None, true, head),
        (point, true, false)
    );
    assert_eq!(
        crate::display_shading::advanced_lights(
            &operandi_core::Scene::default(),
            Some(Lighting::Scene),
            false,
            head
        ),
        (KeyLight::None, false, false)
    );
}

#[test]
fn advanced_shader_options_reach_independent_uniform_fields() {
    let mut look = crate::gpu::Look::of(view_display::Group {
        style: Style::Advanced,
        ..Default::default()
    });
    let defaults = look.advanced_uniform();
    assert_eq!(defaults, [2., 1., 1., 1., 1., 1., 0., 0.]);
    for (index, edit) in [
        (
            0,
            (|opt: &mut Options| opt.detail = Detail::Simple) as fn(&mut Options),
        ),
        (1, |opt| opt.textures = false),
        (2, |opt| opt.normal_maps = false),
        (3, |opt| opt.bump_maps = false),
        (4, |opt| opt.dither = Dither::Off),
        (5, |opt| opt.shadow_filter = false),
    ] {
        look.advanced = Options::default();
        edit(&mut look.advanced);
        let mut expected = defaults;
        expected[index] = 0.;
        assert_eq!(look.advanced_uniform(), expected);
    }
    assert!(!Detail::Simple.shadows());
    assert!(Detail::Basic.shadows());
    assert!(Detail::Full.shadows());
    assert_eq!(Anisotropic::Off.clamp(), 1);
    assert_eq!(Anisotropic::GpuMax.clamp(), 16);
    for (size, mib) in [
        (ShadowResolution::Low, 4),
        (ShadowResolution::Mid, 16),
        (ShadowResolution::High, 64),
    ] {
        assert_eq!(
            crate::gpu_memory::shadow_map_bytes(size.pixels()),
            mib << 20
        );
    }
}

// Purely generated floor and material samples, shared by the capture and
// GPU frame checks. No file from a user's scene is used.
fn sample_scene(app: &mut Operandi) {
    use operandi_core::{Material, preset::matcap::sphere};
    let mut add = |mesh, translation| {
        app.run(Command::NewMesh);
        let item = app.editor.scene.active_mut().unwrap();
        item.mesh = operandi_core::MeshSlot::from(mesh);
        item.transform.translation = translation;
    };
    add(
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(4.3, 0.08, 3.2)).unwrap(),
        DVec3::new(0., -0.06, 0.),
    );
    add(
        sphere(48, 24, "Copper").unwrap(),
        DVec3::new(-0.72, 0.52, 0.0),
    );
    add(sphere(48, 24, "Blue").unwrap(), DVec3::new(0.64, 0.52, 0.1));
    for (tag, color, specular) in [
        ("Copper", [0.62, 0.19, 0.08], 0.77),
        ("Blue", [0.04, 0.30, 0.62], 0.55),
    ] {
        app.editor.scene.materials.insert(
            tag.into(),
            Material {
                color,
                specular,
                diffuse: 1.,
                ..Default::default()
            },
        );
    }
    app.editor.scene.select_item(None);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    app.display.settings.drawing.grid = false;
    app.display.settings.inactive.overlay = view_display::Overlay::Uniform;
    app.camera.view = View::Perspective;
    app.frame(false);
}

fn picture(app: &mut Operandi, ctx: &Context) -> image::RgbaImage {
    for _ in 0..3 {
        let _ = crate::tests::draw(app, ctx, vec2(1260., 820.), vec![]);
    }
    let ([w, h], pixels) = app
        .viewport_gpu
        .as_ref()
        .unwrap()
        .read_view(app.active_view)
        .unwrap();
    image::RgbaImage::from_raw(w, h, pixels).unwrap()
}

#[test]
fn advanced_offscreen_presets_change_the_picture() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Advanced capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);

    // The previous defaults for this untextured scene.
    set(&mut app, "advancedShadowResolution", "Mid");
    set(&mut app, "advancedDither", "Off");
    let before = picture(&mut app, &ctx);
    set(&mut app, "advancedPreset", "Quality");
    let quality = picture(&mut app, &ctx);
    assert_eq!(app.viewport_gpu.as_ref().unwrap().shadow_bytes(), 80 << 20);
    set(&mut app, "advancedPreset", "{Simplified Modelling}");
    let simplified = picture(&mut app, &ctx);
    assert_ne!(before, quality);
    assert_ne!(quality, simplified);
    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [
            ("before", before),
            ("quality", quality),
            ("simplified", simplified),
        ] {
            pixels
                .save(std::path::Path::new(&folder).join(format!("avp-{label}.png")))
                .unwrap();
        }
    }

    set(&mut app, "advancedPreset", "Quality");
    let filtered = picture(&mut app, &ctx);
    set(&mut app, "advancedShadowFilter", "false");
    assert_ne!(picture(&mut app, &ctx), filtered);
    // The sample hides the grid. Hide the ground axes too so the comparison
    // below only toggles widgets painted outside the GPU picture.
    app.display.settings.drawing.grid_axes = false;
    let fill_with_wire = picture(&mut app, &ctx);
    set(&mut app, "advancedDisplay", "{Without Wireframe}");
    let with_widgets = picture(&mut app, &ctx);
    assert_ne!(with_widgets, fill_with_wire);
    assert!(!app.advanced_widgets_hidden());
    set(
        &mut app,
        "advancedDisplay",
        "{Without Wireframe and Widgets}",
    );
    assert!(app.advanced_widgets_hidden());
    assert_eq!(picture(&mut app, &ctx), with_widgets);
    set(&mut app, "advancedDetail", "Simple");
    let flat = picture(&mut app, &ctx);
    app.execute("view3d.showGnzShadows false");
    assert_eq!(picture(&mut app, &ctx), flat);
    set(&mut app, "advancedDetail", "Full");
    let ordered = picture(&mut app, &ctx);
    set(&mut app, "advancedDither", "Off");
    assert_ne!(picture(&mut app, &ctx), ordered);
}

fn add_test_maps(app: &mut Operandi) {
    use operandi_core::shader_tree::{NewLayer, NodeKind, TextureEffect, TextureSource};
    let folder = app.environment.paths().data_root().to_owned();
    let path = folder.join("avp-test-map.png");
    let pixels = image::RgbImage::from_fn(64, 64, |x, y| {
        let ramp = ((x + y) % 16) as u8;
        image::Rgb([32 + ramp * 12, 128, 240])
    });
    pixels.save(&path).unwrap();
    let scene = &mut app.editor.scene;
    scene.images.push(operandi_core::backdrop::SceneImage {
        id: 100,
        name: "Generated relief map".into(),
        path: path.to_string_lossy().into_owned(),
        width: 64,
        height: 64,
    });
    let tree = &mut scene.shader_tree;
    let base = tree.material_for_tag("Default").unwrap();
    let mut node = tree.get(base).unwrap().clone();
    if let NodeKind::Material(m) = &mut node.kind {
        m.bump_amplitude = 0.09;
    }
    tree.replace(node).unwrap();
    for effect in [
        TextureEffect::DiffuseColor,
        TextureEffect::Normal,
        TextureEffect::Bump,
    ] {
        let id = tree.add(NewLayer::Constant, Some(base)).unwrap();
        let mut node = tree.get(id).unwrap().clone();
        if let NodeKind::Texture(t) = &mut node.kind {
            t.effect = effect;
            t.source = TextureSource::ImageMap {
                image: Some(100),
                settings: Default::default(),
            };
        }
        tree.replace(node).unwrap();
    }
}

#[test]
fn advanced_texture_and_relief_switches_change_pixels_without_repacking_geometry() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Advanced texture render skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    sample_scene(&mut app);
    add_test_maps(&mut app);
    app.execute("view3d.showGnzShadows false");
    set(&mut app, "advancedDisplay", "{Without Wireframe}");
    let mapped = picture(&mut app, &ctx);
    let built = app.resident_cache.builds();
    set(&mut app, "advancedNormalMaps", "false");
    let without_normals = picture(&mut app, &ctx);
    assert_ne!(without_normals, mapped);
    set(&mut app, "advancedNormalMaps", "true");
    set(&mut app, "advancedBumpMaps", "false");
    let without_bump = picture(&mut app, &ctx);
    assert_ne!(without_bump, mapped);
    assert_ne!(without_bump, without_normals);
    set(&mut app, "advancedAnisotropic", "{GPU Max}");
    let _ = picture(&mut app, &ctx);
    assert!(app.viewport_gpu.as_ref().unwrap().anisotropic_enabled());
    set(&mut app, "advancedTextures", "false");
    assert_ne!(picture(&mut app, &ctx), without_bump);
    assert!(!app.viewport_gpu.as_ref().unwrap().anisotropic_enabled());
    assert_eq!(app.resident_cache.builds(), built);
}

// Three generated patches viewed head-on. A positive coefficient makes a
// ridge toward the camera, a negative coefficient makes a valley.
fn curvature_patch(bend: f64) -> operandi_core::Mesh {
    const CELLS: u32 = 12;
    let mut mesh = operandi_core::Mesh::default();
    for row in 0..=CELLS {
        for col in 0..=CELLS {
            let x = f64::from(col) / f64::from(CELLS) - 0.5;
            let y = f64::from(row) / f64::from(CELLS) - 0.5;
            mesh.vertices
                .push(DVec3::new(x, y, -bend * (x * x + y * y)));
        }
    }
    for row in 0..CELLS {
        for col in 0..CELLS {
            let first = row * (CELLS + 1) + col;
            mesh.faces.push(operandi_core::mesh::Face {
                vertices: vec![first, first + 1, first + CELLS + 2, first + CELLS + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    mesh
}

fn curvature_scene(app: &mut Operandi) -> [DVec3; 3] {
    let centers = [-1.2, 0., 1.2].map(|x| DVec3::new(x, 0., 0.));
    for (center, bend) in centers.into_iter().zip([1., 0., -1.]) {
        app.run(Command::NewMesh);
        let item = app.editor.scene.active_mut().unwrap();
        item.mesh = curvature_patch(bend).into();
        item.transform.translation = center;
    }
    app.editor.scene.select_item(None);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    app.display.settings.drawing.grid = false;
    app.display.settings.drawing.grid_axes = false;
    app.camera.view = View::Front;
    app.frame(false);
    set(app, "advancedDetail", "Simple");
    set(app, "advancedDither", "Off");
    set(app, "advancedDisplay", "{Without Wireframe and Widgets}");
    centers
}

fn patch_luminance(app: &Operandi, pixels: &image::RgbaImage, center: DVec3) -> f64 {
    let bounds = Rect::from_min_size(
        Pos2::ZERO,
        vec2(pixels.width() as f32, pixels.height() as f32),
    );
    let (p, _) = app.camera.project(center, bounds).unwrap();
    let (x, y) = (p.x as u32, p.y as u32);
    let mut sum = 0;
    for row in y - 5..=y + 5 {
        for col in x - 5..=x + 5 {
            sum += u32::from(pixels.get_pixel(col, row).0[0]);
        }
    }
    f64::from(sum) / 121.
}

#[test]
fn advanced_curvature_fast_brightens_ridges_and_darkens_valleys() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Curvature capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let centers = curvature_scene(&mut app);
    let before = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureDisplay", "Viewport");
    set(&mut app, "advancedCurvatureMode", "Fast");
    set(&mut app, "advancedCurvatureIntensity", "100");
    let after = picture(&mut app, &ctx);
    let changes =
        centers.map(|p| patch_luminance(&app, &after, p) - patch_luminance(&app, &before, p));
    assert!(
        changes[0] > 1.,
        "Convex, flat, concave differences: {changes:?}"
    );
    assert_eq!(changes[1], 0., "{changes:?}");
    assert!(changes[2] < -1., "{changes:?}");
    app.display.settings.active.style = Style::Solid;
    app.display.settings.inactive.style = Style::Solid;
    let solid_curvature = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureIntensity", "0");
    assert_eq!(picture(&mut app, &ctx), solid_curvature);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    assert_eq!(picture(&mut app, &ctx), before);
    set(&mut app, "advancedCurvatureIntensity", "100");
    set(&mut app, "advancedCurvatureDisplay", "Off");
    assert_eq!(picture(&mut app, &ctx), before);

    let first = app.editor.scene.items[0].id;
    add_curvature_layer(&mut app, first);
    let material_before = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureDisplay", "Material");
    let material_after = picture(&mut app, &ctx);
    let changes = centers.map(|p| {
        patch_luminance(&app, &material_after, p) - patch_luminance(&app, &material_before, p)
    });
    assert!(changes[0] > 1., "Curvature material changes: {changes:?}");
    assert_eq!(&changes[1..], &[0., 0.]);

    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [("before", before), ("fast", after)] {
            pixels
                .save(std::path::Path::new(&folder).join(format!("curvature-{label}.png")))
                .unwrap();
        }
    }
}

fn add_curvature_layer(app: &mut Operandi, item: u64) {
    use operandi_core::process_occlusion::OcclusionType;
    use operandi_core::shader_tree::{ItemMask, NewLayer, NodeKind, TextureSource};
    let tree = &mut app.editor.scene.shader_tree;
    let group = tree.add(NewLayer::Group, None).unwrap();
    let mut node = tree.get(group).unwrap().clone();
    let NodeKind::Group(mask) = &mut node.kind else {
        unreachable!()
    };
    mask.item = ItemMask::Item(item);
    tree.replace(node).unwrap();
    let texture = tree.add(NewLayer::Occlusion, Some(group)).unwrap();
    let mut node = tree.get(texture).unwrap().clone();
    let NodeKind::Texture(texture) = &mut node.kind else {
        unreachable!()
    };
    let TextureSource::Occlusion(occlusion) = &mut texture.source else {
        unreachable!()
    };
    occlusion.kind = OcclusionType::Curvature;
    tree.replace(node).unwrap();
}

#[test]
fn advanced_curvature_screen_modes_use_distinct_surface_information() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Curvature capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let centers = curvature_scene(&mut app);
    let before = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureDisplay", "Viewport");
    set(&mut app, "advancedCurvatureIntensity", "100");
    set(
        &mut app,
        "advancedCurvatureMode",
        "{Screen-Space Geometric}",
    );
    let geometric = picture(&mut app, &ctx);
    set(&mut app, "advancedCurvatureMode", "{Screen-Space Normals}");
    let normals = picture(&mut app, &ctx);

    for pixels in [&geometric, &normals] {
        let changes =
            centers.map(|p| patch_luminance(&app, pixels, p) - patch_luminance(&app, &before, p));
        assert!(
            changes[0] > 1.,
            "Convex, flat, concave differences: {changes:?}"
        );
        assert_eq!(changes[1], 0., "{changes:?}");
        assert!(changes[2] < -1., "{changes:?}");
    }
    assert_ne!(geometric, normals);
    set(&mut app, "advancedCurvatureDisplay", "Off");
    assert_eq!(picture(&mut app, &ctx), before);

    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        for (label, pixels) in [("geometric", geometric), ("normals", normals)] {
            pixels
                .save(std::path::Path::new(&folder).join(format!("curvature-{label}.png")))
                .unwrap();
        }
    }
}
