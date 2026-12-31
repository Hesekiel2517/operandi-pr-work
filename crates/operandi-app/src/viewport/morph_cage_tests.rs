//! The Cage drawing style of meshes shown at a morph (MCG-06..18).
use crate::tests::draw;
use crate::*;
use glam::DVec3;

const SIZE: egui::Vec2 = egui::vec2(1100., 800.);

/// A cube whose top is raised by 0.6 in the picked morph "Up".
fn app() -> Operandi {
    let mut a = Operandi::empty();
    a.force_resident = true;
    a.run(Command::NewMesh);
    let item = a.editor.scene.active_mut().unwrap();
    item.mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
        .unwrap()
        .into();
    a.run(Command::Mode(Mode::Vertex));
    let points = &a.editor.scene.active().unwrap().mesh.vertices;
    let top: Vec<u32> = (0..points.len())
        .filter(|&i| points[i].y > 0.)
        .map(|i| i as u32)
        .collect();
    assert_eq!(top.len(), 4);
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    let morphs = &mut mesh.attributes.relative_morphs;
    let morph = morphs.entry("Up".into()).or_default();
    for v in top {
        morph.insert(v, DVec3::Y * 0.6);
    }
    a.run(Command::Mode(Mode::Polygon));
    a.editor.picked_morphs = vec!["Up".into()];
    a
}

fn frames(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
}

#[test]
fn a_view_draws_a_cage_only_with_a_picked_morph() {
    let ctx = Context::default();
    let mut a = app();
    frames(&mut a, &ctx);
    assert!(a.morph_cage.borrow().caged().is_empty(), "Default");
    a.execute("operandi.view3d.morphStyle Cage");
    assert!(a.last_failure.is_none(), "{}", a.status);
    frames(&mut a, &ctx);
    let id = a.editor.scene.selection.item.unwrap();
    assert_eq!(a.morph_cage.borrow().caged(), [id]);
    assert_eq!(
        a.morph_cage.borrow().counts(id),
        (12, 4),
        "edges, moved points"
    );
    assert_eq!(
        a.morph_cage.borrow().triangles(),
        12,
        "Shade is on at first"
    );
    a.execute("operandi.view3d.morphShade false");
    frames(&mut a, &ctx);
    assert_eq!(a.morph_cage.borrow().triangles(), 0);
    // MCG-16: the picked polygon keeps its fill on the morphed mesh.
    a.editor.scene.selection.faces = vec![0].into();
    frames(&mut a, &ctx);
    assert_eq!(a.morph_cage.borrow().triangles(), 2);
    // MCG-18: without a picked morph nothing is left of it.
    a.editor.picked_morphs.clear();
    frames(&mut a, &ctx);
    assert!(a.morph_cage.borrow().caged().is_empty());
}

#[test]
fn the_rows_set_the_look_and_read_it_back() {
    let mut a = Operandi::empty();
    let history = a.editor.history.undo.len();
    for (line, want) in [
        ("morphStyle", "Cage"),
        ("morphShade", "false"),
        ("morphShadeOpacity", "0.5"),
        ("morphVectorColor", "1,0,0"),
    ] {
        a.execute(&format!("operandi.view3d.{line} {want}"));
        assert!(a.last_failure.is_none(), "{line}: {}", a.status);
        a.execute(&format!("operandi.view3d.{line} ?"));
        assert_eq!(a.status, want, "{line}");
    }
    let look = a.display.settings.drawing.morph_cage;
    assert!(look.cage && !look.shade.on);
    assert_eq!((look.shade.opacity, look.vector.color), (50, [255, 0, 0]));
    assert_eq!(a.editor.history.undo.len(), history, "no undo step");
}

/// The picture of the view, or `None` without a graphics card.
fn picture(a: &mut Operandi, ctx: &Context) -> image::RgbaImage {
    frames(a, ctx);
    let gpu = a.viewport_gpu.as_ref().unwrap();
    let ([w, h], pixels) = gpu.read_view(a.active_view).unwrap();
    let image = image::RgbaImage::from_raw(w, h, pixels).unwrap();
    if let Some(folder) = std::env::var_os("OPERANDI_AVP_CAPTURE_DIR") {
        let name = format!("cage-{}.png", ctx.cumulative_pass_nr());
        image
            .save(std::path::Path::new(&folder).join(name))
            .unwrap();
    }
    image
}

#[test]
fn the_card_draws_each_part() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    crate::theme::install(&ctx);
    let mut a = app();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    let plain = picture(&mut a, &ctx);
    a.execute("operandi.view3d.morphStyle Cage");
    let mut last = picture(&mut a, &ctx);
    assert_ne!(last, plain);
    // Each switch takes something away, and Vector's color is only there
    // while it is on.
    let cyan = |i: &image::RgbaImage| {
        i.pixels()
            .filter(|p| p[2] > 150 && p[0] < 110 && p[1] > 150)
            .count()
    };
    assert!(cyan(&last) > 100, "{}", cyan(&last));
    for part in ["Vector", "Shade", "Wireframe"] {
        a.execute(&format!("operandi.view3d.morph{part} false"));
        let now = picture(&mut a, &ctx);
        assert_ne!(now, last, "{part}");
        last = now;
    }
    assert_eq!(cyan(&last), 0);
    a.editor.scene.selection.faces = vec![0, 1, 2, 3, 4, 5].into();
    assert_ne!(picture(&mut a, &ctx), last, "picked polygons");
}
