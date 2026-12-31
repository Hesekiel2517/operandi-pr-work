//! Scenes with many pictures (issue #2928: a playfield covered in decals).
//! A surface past the 12th used to draw in one colour, and a scene's 65th
//! picture as its average.
use crate::graphics::picture_stacks::Room;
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
        // No two the same; all red with no blue (`decal_pixels`).
        let pixel = [255 - (k / 200) as u8 * 20, 255 - (k % 200) as u8, 0, 255];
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
            DVec3::new((k % 10) as f64 - 4.5, (k / 10 % 10) as f64 - 4.5, 0.)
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

/// The playfield's fill and materials on a card with this `room`.
fn drawn(
    count: usize,
    room: Room,
    dir: &std::path::Path,
) -> (Vec<u32>, std::sync::Arc<crate::gpu_scene::GpuMaterials>) {
    let scene = playfield(count, dir);
    let mut resident = crate::gpu_scene::Resident::default();
    resident.set_picture_room(room);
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

/// A card whose stacks hold two pictures each has room for 24: every
/// polygon still draws per pixel, the two past them as their average colour
/// and cut off at their own edges.
#[test]
fn decals_past_the_room_stay_in_their_place() {
    let dir = scratch("many-decals");
    let two = Room {
        layers: 2,
        ..Default::default()
    };
    let (programs, m) = drawn(26, two, &dir);
    assert!(!programs.is_empty() && programs.iter().all(|&p| p != 0));
    assert_eq!(m.images.len(), 24);
    let averages: Vec<[f32; 4]> = (0..26)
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
    assert_eq!(flat, 2, "the two without room are plain colours");
    assert!(m.source.contains("op_flat(op_params"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Any graphics card reads hundreds of decals on one surface.
#[test]
fn any_card_reads_hundreds_of_decals() {
    let dir = scratch("roomy-decals");
    let (programs, m) = drawn(200, Room::default(), &dir);
    assert!(!programs.is_empty() && programs.iter().all(|&p| p != 0));
    assert_eq!(m.images.len(), 200);
    assert_eq!(m.stacks.len(), 1, "all of one size: one stack");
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
/// used to be) and 70 (more than the 64 after that) each cover their own places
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

/// A view goes from few pictures to many and back, with glass and patches
/// on screen: each picture is the one a fresh view draws, and the card's
/// memory comes back.
#[test]
fn a_view_draws_the_same_after_its_pictures_change() {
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
    for count in [1, 14, 70, 1] {
        let kept = show_with_glass(&mut a, &ctx, count, &dir);
        let (mut fresh, ctx) = view().unwrap();
        let new = show_with_glass(&mut fresh, &ctx, count, &dir);
        let apart = |(p, q): (&u8, &u8)| p.abs_diff(*q) > 2;
        let bytes = |a: &crate::Operandi| a.viewport_gpu.as_ref().unwrap().picture_bytes();
        assert_eq!(bytes(&a), bytes(&fresh), "{count} decals");
        let far = kept.iter().zip(&new).filter(|&pair| apart(pair)).count();
        assert!(far < 200, "{count} decals: {far} values differ");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Tiles across a wall of pictures.
const ACROSS: usize = 25;

/// The colour channels (0 red, 1 green, 2 blue) of picture `k`'s left and
/// right halves, never the same: a picture drawn as its average shows.
fn halves(k: usize) -> [usize; 2] {
    [k % 3, (k % 3 + 1 + k / 3 % 2) % 3]
}

/// A wall of `count` square tiles, each its own material with its own
/// picture of `side` pixels (every fourth one half that high).
fn wall(count: usize, side: u32, dir: &std::path::Path) -> operandi_core::Scene {
    use glam::DVec2;
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mut mesh = Mesh::default();
    let mut faces = Vec::new();
    for k in 0..count {
        let at = DVec3::new((k % ACROSS) as f64, -((k / ACROSS) as f64), 0.);
        let first = mesh.vertices.len() as u32;
        let corners = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)];
        mesh.vertices
            .extend(corners.map(|(x, y)| at + DVec3::new(x, y, 0.)));
        faces.push(operandi_core::mesh::Face {
            vertices: (first..first + 4).collect(),
            uv: Some(corners.map(|(x, y)| DVec2::new(x, y)).to_vec()),
            material: format!("Tile {k}").as_str().into(),
            smooth: false,
            part: None,
            material_label: None,
        });
        let (w, h) = (side, if k % 4 == 3 { side / 2 } else { side });
        let mut rgba = vec![0; (w * h * 4) as usize];
        for (i, px) in rgba.chunks_mut(4).enumerate() {
            let half = usize::from(i as u32 % w >= w / 2);
            px[halves(k)[half]] = 255;
            px[3] = 255;
        }
        let path = dir.join(format!("tile-{side}-{k}.png"));
        image::save_buffer(&path, &rgba, w, h, image::ExtendedColorType::Rgba8).unwrap();
        let name = format!("Tile {k}");
        let tree = &mut e.scene.shader_tree;
        let material = tree.ensure_material(&name, &Default::default()).unwrap();
        let layer = tree.next_id;
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::ImageMap,
            selected: Some(material),
        }))
        .unwrap();
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
            node: layer,
            image: Some((path.to_string_lossy().into_owned(), w, h)),
        }))
        .unwrap();
    }
    mesh.faces = faces.into();
    let item = e.scene.items.iter_mut().find(|i| i.is_mesh()).unwrap();
    item.mesh = mesh.into();
    e.scene
}

/// The wall on the graphics card: how many tiles show their own picture,
/// and the bytes the pictures take. `None` without a graphics card.
fn tiles_shown(count: usize, side: u32, card: Option<u64>) -> Option<(usize, u64)> {
    let state = crate::performance_tests::headless_gpu()?;
    let dir = scratch(&format!("wall-{count}-{side}"));
    let ctx = eframe::egui::Context::default();
    crate::theme::install(&ctx);
    let mut a = crate::Operandi::empty();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.editor.scene = wall(count, side, &dir);
    a.editor.scene.select_item(None);
    a.run(Command::Mode(operandi_core::Mode::Item));
    a.display.settings.drawing.grid = false;
    a.camera.view = crate::camera::View::Perspective;
    if let Some(budget) = card {
        a.gpu_memory
            .set_test_card_reading(crate::gpu_memory::Sample { used: 0, budget });
    }
    a.frame(false);
    (a.camera.yaw, a.camera.pitch) = (0., 0.);
    for _ in 0..6 {
        let _ = crate::tests::draw(&mut a, &ctx, eframe::egui::vec2(1000., 800.), vec![]);
    }
    let gpu = a.viewport_gpu.as_ref().unwrap();
    let bytes = gpu.picture_bytes();
    let (_, [w, h], rgba) = gpu.read_views().remove(0);
    let _ = std::fs::remove_dir_all(&dir);
    // A tile's half has one strong channel; the view around them is grey.
    let channel = |x: usize, y: usize| {
        let p = &rgba[(y * w as usize + x) * 4..][..3];
        let c = (0..3).max_by_key(|&c| p[c]).unwrap();
        (0..3)
            .all(|o| o == c || p[c] > p[o].saturating_add(60))
            .then_some(c)
    };
    let (mut lo, mut hi) = ([usize::MAX; 2], [0; 2]);
    for y in 0..h as usize {
        for x in 0..w as usize {
            if channel(x, y).is_some() {
                lo = [lo[0].min(x), lo[1].min(y)];
                hi = [hi[0].max(x + 1), hi[1].max(y + 1)];
            }
        }
    }
    let rows = count.div_ceil(ACROSS);
    let tile = [
        (hi[0] - lo[0]) as f64 / count.min(ACROSS) as f64,
        (hi[1] - lo[1]) as f64 / rows as f64,
    ];
    assert!(tile[0] > 6., "tiles big enough to read: {tile:?}");
    let shown = (0..count).filter(|&k| {
        let y = lo[1] as f64 + (0.5 + (k / ACROSS) as f64) * tile[1];
        (0..2).all(|half| {
            let x = lo[0] as f64 + ((k % ACROSS) as f64 + [0.25, 0.75][half]) * tile[0];
            channel(x as usize, y as usize) == Some(halves(k)[half])
        })
    });
    Some((shown.count(), bytes))
}

/// Every picture of a scene shows, however many there are (the 65th used
/// to be a flat average).
#[test]
fn a_scene_shows_every_one_of_its_pictures() {
    let Some((shown, _)) = tiles_shown(200, 64, None) else {
        println!("no graphics device; skipped");
        return;
    };
    assert_eq!(shown, 200);
}

/// Pictures that wouldn't fit the card shrink until they do, and all show.
#[test]
fn pictures_past_the_cards_memory_shrink() {
    const MB: u64 = 1 << 20;
    // Two fifths of it for the pictures: 40 MB, of the 75 they'd take.
    let Some((shown, bytes)) = tiles_shown(65, 512, Some(100 * MB)) else {
        println!("no graphics device; skipped");
        return;
    };
    assert_eq!(shown, 65);
    assert!((10 * MB..40 * MB).contains(&bytes), "{bytes}");
}
