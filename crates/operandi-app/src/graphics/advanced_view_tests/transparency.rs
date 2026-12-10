//! Generated crossed glass panes and an opaque blocker, through the normal viewport.
use super::*;
use crate::view::advanced_view::{PeelDepth, Transparency, TransparencyMode};
use operandi_core::shader_tree::NodeKind;

const MODE: &str = "advancedTransparency";
const DEPTH: &str = "advancedTransparencyDepth";
const LAYERS: &str = "advancedTransparencyLayers";
const CULL: &str = "advancedTransparencyCull";
const VISIBLE_DELTA: u8 = 5;

#[test]
fn transparency_commands_roundtrip_per_view() {
    let mut app = Operandi::empty();
    app.start_layouts();
    app.display.settings.active.style = Style::Advanced;
    assert_eq!(
        app.display.settings.drawing.advanced.transparency,
        Transparency::default()
    );
    for (command, argument) in [
        (MODE, "Correct"),
        (DEPTH, "Shallow"),
        (LAYERS, "3"),
        (CULL, "true"),
    ] {
        set(&mut app, command, argument);
        set(&mut app, command, "?");
        assert_eq!(app.status, argument);
    }

    let expected = Transparency {
        mode: TransparencyMode::Correct,
        depth: PeelDepth::Shallow,
        layers: 3,
        cull: true,
    };
    app.split_view();
    let other = app.active_view;
    set(&mut app, MODE, "Off");
    app.activate_view(0);
    app.persist_layout_file();
    let mut reopened = Operandi::empty();
    reopened.environment = app.environment.clone();
    reopened.start_layouts();
    assert_eq!(
        reopened.display.settings.drawing.advanced.transparency,
        expected
    );
    reopened.activate_view(other);
    assert_eq!(
        reopened.display.settings.drawing.advanced.transparency.mode,
        TransparencyMode::Off
    );
}

fn slab(app: &mut Operandi, tag: &str, size: DVec3, at: DVec3, angle: f64) {
    app.editor.scene.new_mesh().unwrap();
    let mut mesh = operandi_core::Mesh::box_mesh(DVec3::ZERO, size, 1).unwrap();
    for face in &mut mesh.faces {
        face.material = tag.into();
    }
    let item = app.editor.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    item.transform.translation = at;
    item.transform.rotation.y = angle.to_radians();
}

fn material(app: &mut Operandi, tag: &str, rgb: [f64; 3], transparency: f64) {
    let tree = &mut app.editor.scene.shader_tree;
    let id = tree.ensure_material(tag, &Default::default()).unwrap();
    let mut node = tree.get(id).unwrap().clone();
    let NodeKind::Material(m) = &mut node.kind else {
        panic!("expected a material");
    };
    m.diffuse_color = rgb;
    m.diffuse_amount = 0.8;
    m.transparent_amount = transparency;
    m.transparent_color = rgb.map(|channel| 0.5 + 0.5 * channel);
    tree.replace(node).unwrap();
}

fn scene(app: &mut Operandi) {
    slab(app, "Amber", DVec3::new(3., 1.8, 0.08), DVec3::ZERO, 26.);
    slab(
        app,
        "Blue",
        DVec3::new(3., 1.8, 0.08),
        DVec3::new(0., 0., 0.11),
        -26.,
    );
    slab(
        app,
        "Clear",
        DVec3::new(3., 1.8, 0.04),
        DVec3::new(0., 0., -1.1),
        0.,
    );
    slab(
        app,
        "Backing",
        DVec3::new(3.5, 2.2, 0.04),
        DVec3::new(0., 0., -1.25),
        0.,
    );
    slab(
        app,
        "Backing",
        DVec3::new(0.22, 1.25, 0.12),
        DVec3::new(0., 0., 0.95),
        0.,
    );
    material(app, "Amber", [1., 0.17, 0.025], 0.57);
    material(app, "Blue", [0.025, 0.24, 1.], 0.57);
    material(app, "Clear", [0.7, 0.85, 0.9], 0.76);
    material(app, "Backing", [0.78, 0.8, 0.76], 0.);
    app.editor.scene.select_item(None);
    app.display.settings.active.style = Style::Advanced;
    app.display.settings.inactive.style = Style::Advanced;
    app.display.settings.drawing.grid = false;
    app.display.settings.drawing.grid_axes = false;
    app.display.settings.drawing.shadows = false;
    app.camera.view = View::Front;
    app.frame(false);
    set(app, "advancedDither", "Off");
    set(app, "advancedDisplay", "{Without Wireframe and Widgets}");
}

fn changed(a: &image::RgbaImage, b: &image::RgbaImage, delta: u8) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(a, b)| {
            a.0[..3]
                .iter()
                .zip(&b.0[..3])
                .any(|(i, j)| i.abs_diff(*j) >= delta)
        })
        .count()
}

#[test]
fn transparency_peels_intersections_and_respects_opaque_depth() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        eprintln!("Transparency capture skipped because no graphics adapter is available");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    scene(&mut app);
    let fast = picture(&mut app, &ctx);
    set(&mut app, MODE, "Correct");
    let correct = picture(&mut app, &ctx);

    app.editor.scene.items.reverse();
    let reversed = picture(&mut app, &ctx);

    set(&mut app, DEPTH, "Shallow");
    set(&mut app, LAYERS, "1");
    let shallow = picture(&mut app, &ctx);
    set(&mut app, LAYERS, "4");
    let four = picture(&mut app, &ctx);

    set(&mut app, DEPTH, "Full");
    set(&mut app, CULL, "true");
    let culled = picture(&mut app, &ctx);
    set(&mut app, CULL, "false");
    set(&mut app, MODE, "Off");
    let off = picture(&mut app, &ctx);
    if let Some(dir) = std::env::var_os("OPERANDI_TRANSPARENCY_CAPTURE_DIR") {
        let dir = std::path::Path::new(&dir);
        for (name, image) in [
            ("fast", &fast),
            ("correct", &correct),
            ("reversed", &reversed),
            ("shallow", &shallow),
            ("four", &four),
            ("culled", &culled),
            ("off", &off),
        ] {
            image
                .save(dir.join(format!("transparency-{name}.png")))
                .unwrap();
        }
    }

    assert!(changed(&fast, &correct, VISIBLE_DELTA) > 2_000);
    // The four pairs of crossing faces can tie at individual sample
    // columns. Allow those seams, which extend along the height of a pane.
    let reordered = changed(&correct, &reversed, VISIBLE_DELTA);
    assert!(
        reordered < 4 * correct.height() as usize,
        "{reordered} pixels changed after reversing the draw order"
    );
    assert!(changed(&shallow, &four, VISIBLE_DELTA) > 2_000);
    // The four closest faces attenuate the two deepest ones to a small
    // change in the final 8-bit picture. Compare pictures in the same order.
    assert!(
        changed(&four, &reversed, 1) > 2_000,
        "Full should peel the two additional layers"
    );
    assert!(changed(&culled, &correct, VISIBLE_DELTA) > 2_000);
    assert_eq!(app.viewport_gpu.as_ref().unwrap().peel_bytes(), 0);
    assert!(changed(&off, &correct, VISIBLE_DELTA) > 2_000);
    let centre = (off.width() / 2, off.height() / 2);
    let opaque = off.get_pixel(centre.0, centre.1);
    assert_eq!(opaque[3], 255);
    assert_eq!(opaque, correct.get_pixel(centre.0, centre.1));
    assert_eq!(opaque, shallow.get_pixel(centre.0, centre.1));
}

#[test]
fn transparency_releases_memory_before_meshes_and_recovers() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    scene(&mut app);
    let fast = picture(&mut app, &ctx);
    let mesh_bytes = app.viewport_gpu.as_ref().unwrap().held_bytes();
    set(&mut app, MODE, "Correct");
    let correct = picture(&mut app, &ctx);
    let gpu = app.viewport_gpu.as_ref().unwrap();
    let bytes = gpu.peel_bytes();
    assert!(bytes > 0);
    assert_eq!(gpu.held_bytes(), mesh_bytes);
    assert_eq!(app.memory_readout().card, mesh_bytes + bytes);

    use crate::gpu_memory::Sample;
    let budget = bytes * 10;
    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 9 / 10,
        budget,
    });
    app.watch_gpu_memory();
    assert_eq!(app.viewport_gpu.as_ref().unwrap().peel_bytes(), 0);
    assert!(app.gpu_memory.stand_ins.is_empty());

    app.gpu_memory.set_test_card_reading(Sample {
        used: budget * 3 / 4,
        budget,
    });
    assert!(
        picture(&mut app, &ctx) == fast,
        "memory pressure should restore Fast"
    );
    assert!(app.gpu_memory.stand_ins.is_empty());
    app.gpu_memory.set_test_card_reading(Sample {
        used: bytes,
        budget,
    });
    assert!(
        picture(&mut app, &ctx) == correct,
        "Correct should recover when the card has room"
    );
}
