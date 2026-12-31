//! A surface with more pictures than the graphics card is given slots for
//! (issue #2928): a playfield covered in decals. It used to lose its whole
//! per-pixel program and draw in one colour, the colour of whichever decal
//! lay over the middle.
use crate::material_gpu::LEAST_IMAGES;
use glam::DVec3;
use operandi_core::shader_tree::{NewLayer, NodeKind, Projection, ShaderTreeEdit, TextureEffect};
use operandi_core::texture_locator::Tiling;
use operandi_core::{Command, Editor, Mesh};

/// The playfield's side; each decal is one metre across.
const SIDE: f64 = 10.;

/// A playfield with `count` decals, each its own picture, placed Planar
/// with Reset tiling so it shows once. The last one lies over the middle.
fn playfield(count: usize, dir: &std::path::Path) -> operandi_core::Scene {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::new(SIDE, SIDE, 0.1), 0)
        .unwrap()
        .into();
    let base = e.scene.shader_tree.material_for_tag("Default").unwrap();
    for k in 0..count {
        let path = dir.join(format!("decal-{k}.png"));
        let pixel = [255, 255 - k as u8, 0, 255];
        image::save_buffer(&path, &pixel, 1, 1, image::ExtendedColorType::Rgba8).unwrap();
        let layer = e.scene.shader_tree.next_id;
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::ImageMap,
            selected: Some(base),
        }))
        .unwrap();
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
            node: layer,
            image: Some((path.to_string_lossy().into_owned(), 1, 1)),
        }))
        .unwrap();
        let mut node = e.scene.shader_tree.get(layer).unwrap().clone();
        let NodeKind::Texture(t) = &mut node.kind else {
            unreachable!()
        };
        t.effect = TextureEffect::DiffuseColor;
        let locator = t.locator.unwrap();
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
            node,
            continuing: false,
        }))
        .unwrap();
        let located = e.scene.item(locator).unwrap();
        let mut settings = located.texture_locator().unwrap().clone();
        let mut transform = located.transform.clone();
        settings.projection = Projection::Planar;
        settings.axis = 2;
        settings.tiling = [Tiling::Reset; 2];
        transform.translation = if k + 1 == count {
            DVec3::ZERO
        } else {
            DVec3::new((k % 10) as f64 - 4.5, (k / 10) as f64 - 4.5, 0.)
        };
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetLocator {
            locator,
            settings: Box::new(settings),
            transform,
            continuing: false,
        }))
        .unwrap();
    }
    e.scene
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The playfield's fill and materials on a card with `slots` image slots.
fn drawn(
    count: usize,
    slots: usize,
    dir: &std::path::Path,
) -> (Vec<u32>, std::sync::Arc<crate::gpu_scene::GpuMaterials>) {
    let scene = playfield(count, dir);
    let mut resident = crate::gpu_scene::Resident::default();
    resident.set_image_slots(slots);
    resident.sync_materials(&scene, false);
    let item = scene.items.iter().find(|i| i.is_mesh()).unwrap();
    let matrix = scene.world_matrix(item.id).unwrap();
    let g = resident.item(item, matrix, None, None, &scene.smoothing).0;
    let materials = resident.gpu_materials().expect("material programs");
    // A corner's instance row starts with the code that colours it per
    // pixel; 0 is the corner's own colour, the same all over.
    let programs = (g.fill.iter())
        .map(|v| materials.instances[v.program as usize][0])
        .collect();
    crate::material_gpu::valid(&crate::gpu::world_shader_for_tests(&materials.source)).unwrap();
    (programs, materials)
}

/// Two decals more than the smallest graphics card has slots for: every
/// polygon still draws per pixel, the two without a slot as their average
/// colour and cut off at their own edges.
#[test]
fn decals_past_the_slots_stay_in_their_place() {
    let dir = scratch("many-decals");
    let (programs, m) = drawn(LEAST_IMAGES + 2, LEAST_IMAGES, &dir);
    assert!(!programs.is_empty() && programs.iter().all(|&p| p != 0));
    assert_eq!(m.images.len(), LEAST_IMAGES);
    let averages: Vec<[f32; 4]> = (0..LEAST_IMAGES + 2)
        .map(|k| {
            let green = eframe::egui::ecolor::linear_f32_from_gamma_u8(255 - k as u8);
            [1., green, 0., 1.]
        })
        .collect();
    let flat = averages
        .iter()
        .filter(|a| {
            m.params
                .iter()
                .any(|p| (0..4).all(|c| (p[c] - a[c]).abs() < 1e-5))
        })
        .count();
    assert_eq!(flat, 2, "the two without a slot are plain colours");
    assert!(m.source.contains("op_flat(op_params"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A card with room for them reads every decal's picture.
#[test]
fn a_card_with_room_reads_every_decal() {
    let dir = scratch("roomy-decals");
    let (programs, m) = drawn(40, operandi_core::shader_wgsl::MAX_IMAGES, &dir);
    assert!(!programs.is_empty() && programs.iter().all(|&p| p != 0));
    assert_eq!(m.images.len(), 40);
    assert!(!m.source.contains("op_flat(op_params"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// How many pixels of the view, looking straight down on the playfield,
/// have a decal's colour (red with no blue). `None` without a graphics card.
///
/// `OPERANDI_KEEP_PICTURES=<folder>` keeps the picture and the scene, for a
/// look and for timing (`OPERANDI_PERF_FILE`).
fn decal_pixels(count: usize, dir: &std::path::Path) -> Option<usize> {
    let state = crate::performance_tests::headless_gpu()?;
    let ctx = eframe::egui::Context::default();
    crate::theme::install(&ctx);
    let mut a = crate::Operandi::empty();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    let keep = std::env::var_os("OPERANDI_KEEP_PICTURES").map(std::path::PathBuf::from);
    let dir = keep.as_deref().unwrap_or(dir);
    a.editor.scene = playfield(count, dir);
    a.editor.scene.select_item(None);
    a.run(Command::Mode(operandi_core::Mode::Item));
    a.display.settings.drawing.grid = false;
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    // The playfield faces world Z, straight at a camera with no turn.
    (a.camera.yaw, a.camera.pitch) = (0., 0.);
    for _ in 0..6 {
        let _ = crate::tests::draw(&mut a, &ctx, eframe::egui::vec2(900., 600.), vec![]);
    }
    let (_, [w, h], rgba) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    if keep.is_some() {
        let picture = image::RgbaImage::from_raw(w, h, rgba.clone()).unwrap();
        picture
            .save(dir.join(format!("{count}-decals.png")))
            .unwrap();
        let scene = dir.join(format!("{count}-decals.opscene"));
        operandi_core::persistence::save(&scene, &a.editor.scene).unwrap();
    }
    let red = |p: &&[u8]| p[0] > 60 && p[2] < p[0] / 2;
    Some(rgba.chunks(4).filter(red).count())
}

/// Drawn on the graphics card: 12 decals, 14 (more than the 12 slots there
/// used to be) and 70 (more than any card is given) each cover their own places
/// and leave the rest of the playfield alone.
#[test]
fn the_view_draws_each_decal_in_its_place() {
    let dir = scratch("drawn-decals");
    let Some(one) = decal_pixels(1, &dir) else {
        println!("no graphics device; skipped");
        return;
    };
    let [full, few, many] = [12, 14, 70].map(|n| decal_pixels(n, &dir).unwrap());
    println!("decal pixels: 1 -> {one}, 12 -> {full}, 14 -> {few}, 70 -> {many}");
    assert!(one > 500, "one decal shows: {one}");
    // Square metres covered; with 70 the middle one lies over others.
    for (pixels, metres) in [(full, 12.), (few, 14.), (many, 69.)] {
        let share = pixels as f64 / one as f64 / metres;
        assert!((0.85..1.15).contains(&share), "{metres} m2: {share:.2}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The playfield with `count` decals behind a sheet of glass and beside a
/// smooth ball that just moved (so it draws as patches), in the view `a`
/// already has. Every kind of drawing that uses the picture slots.
fn show_with_glass(
    a: &mut crate::Operandi,
    ctx: &eframe::egui::Context,
    count: usize,
    dir: &std::path::Path,
) -> Vec<u8> {
    a.editor.scene = playfield(count, dir);
    a.run(Command::NewMesh);
    let mut glass = Mesh::box_mesh(DVec3::ZERO, DVec3::new(4., 4., 0.1), 0).unwrap();
    for face in &mut glass.faces {
        face.material = "Glass".into();
    }
    let item = a.editor.scene.active_mut().unwrap();
    item.mesh = glass.into();
    item.transform.translation.z = 1.;
    let tree = &mut a.editor.scene.shader_tree;
    let id = tree.ensure_material("Glass", &Default::default()).unwrap();
    let mut node = tree.get(id).unwrap().clone();
    let NodeKind::Material(m) = &mut node.kind else {
        unreachable!()
    };
    m.transparent_amount = 0.6;
    tree.replace(node).unwrap();
    a.run(Command::NewMesh);
    let ball = operandi_core::globe_geometry(
        DVec3::new(3., 3., 1.),
        operandi_core::radial::RadialParameters {
            radius: DVec3::ONE,
            sides: 24,
            segments: 24,
        },
    )
    .unwrap();
    let smooth = operandi_core::subdivision::Toggle::Subdivision;
    let ball = operandi_core::subdivision::toggle(&ball, &[], smooth).unwrap();
    a.run(Command::Mode(operandi_core::Mode::Item));
    a.camera.view = crate::camera::View::Perspective;
    (a.camera.yaw, a.camera.pitch) = (0., 0.);
    (a.camera.target, a.camera.distance) = (DVec3::ZERO, 16.);
    let ball_item = a.editor.scene.active().unwrap().id;
    a.editor.scene.select_item(None);
    for shape in 0..3 {
        let mut moved = ball.clone();
        for p in &mut moved.vertices {
            *p += DVec3::new(0.2, 0.1, 0.) * f64::from(shape);
        }
        let item = a.editor.scene.items.iter_mut().find(|i| i.id == ball_item);
        item.unwrap().mesh = moved.into();
        for _ in 0..3 {
            let _ = crate::tests::draw(a, ctx, eframe::egui::vec2(600., 400.), vec![]);
        }
    }
    let gpu = a.viewport_gpu.as_ref().unwrap();
    assert!(gpu.patched_items() > 0, "the ball draws as patches");
    assert!(gpu.peel_bytes() > 0, "the glass draws in layers");
    gpu.read_views().remove(0).2
}

/// A view with room for 12 pictures makes room when a scene needs more, and
/// gives it back after (every draw pays for the room), with glass and
/// patches on screen: each picture is the one a fresh view draws.
#[test]
fn a_view_makes_room_for_pictures_only_while_they_need_it() {
    let dir = scratch("room-for-decals");
    let view = || {
        let state = crate::performance_tests::headless_gpu()?;
        let ctx = eframe::egui::Context::default();
        crate::theme::install(&ctx);
        let mut a = crate::Operandi::empty();
        a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
        for s in [
            &mut a.display.settings.active,
            &mut a.display.settings.inactive,
        ] {
            s.style = crate::view_display::Style::Advanced;
        }
        a.display.settings.drawing.grid = false;
        a.execute("operandi.view3d.advancedTransparency Correct");
        Some((a, ctx))
    };
    let Some((mut a, ctx)) = view() else {
        println!("no graphics device; skipped");
        return;
    };
    let most = a.viewport_gpu.as_ref().unwrap().image_slots();
    let mut room = LEAST_IMAGES;
    for count in [1, 14, 30, 1] {
        let kept = show_with_glass(&mut a, &ctx, count, &dir);
        room = crate::material_gpu::room_for(count, most);
        assert_eq!(a.viewport_gpu.as_ref().unwrap().image_room(), room);
        let (mut fresh, ctx) = view().unwrap();
        let new = show_with_glass(&mut fresh, &ctx, count, &dir);
        let apart = |(p, q): (&u8, &u8)| p.abs_diff(*q) > 2;
        let far = kept.iter().zip(&new).filter(|&pair| apart(pair)).count();
        assert!(far < 200, "{count} decals: {far} values differ");
    }
    assert_eq!(room, LEAST_IMAGES, "and gives it back");
    let _ = std::fs::remove_dir_all(&dir);
}
