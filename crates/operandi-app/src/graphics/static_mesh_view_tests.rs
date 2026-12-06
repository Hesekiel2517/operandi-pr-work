//! A Static Mesh (static_mesh.rs, HS-11) stays packed while the views
//! draw it: its geometry is built once from an open copy that the frame
//! gives back, and later frames (the view turning, the item moving, other
//! items' changes) never open it again.
use crate::tests::draw;
use crate::*;
use operandi_core::item_common::ItemCommonEdit;
use operandi_core::mesh_slot::read_opens;

/// A sphere of 64 sides and 32 segments: big enough to be packed
/// (`PACK_MIN_POLYGONS`), made a Static Mesh with Change Type, in a
/// perspective view drawn until it has settled.
fn static_sphere(state: egui_wgpu::RenderState, ctx: &Context, size: Vec2) -> (Operandi, u64) {
    crate::theme::install(ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    let sphere = operandi_core::radial::globe_geometry(
        glam::DVec3::ZERO,
        operandi_core::radial::RadialParameters {
            radius: glam::DVec3::ONE,
            sides: 64,
            segments: 32,
        },
    )
    .unwrap();
    a.editor.scene.active_mut().unwrap().mesh = sphere.into();
    let id = a.editor.scene.active().unwrap().id;
    a.run(Command::EditItemCommon {
        items: vec![id],
        edit: ItemCommonEdit::StaticMesh(true),
    });
    a.run(Command::Mode(Mode::Item));
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    for _ in 0..4 {
        let _ = draw(&mut a, ctx, size, vec![]);
    }
    (a, id)
}

fn packed(a: &Operandi, id: u64) -> bool {
    a.editor.scene.item(id).unwrap().mesh.is_packed()
}

#[test]
fn a_static_mesh_stays_packed_while_the_views_draw_it() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let size = vec2(900., 600.);
    let ctx = Context::default();
    let (mut a, id) = static_sphere(state, &ctx, size);
    let item = a.editor.scene.item(id).unwrap();
    assert!(item.is_static_mesh() && item.mesh.has_packed());
    assert!(packed(&a, id), "the frames gave the open copy back");
    let triangles = a.resident_cache.drawn_triangles(item);
    assert_eq!(triangles, Some(2 * 64 * 30 + 2 * 64), "and drew all of it");
    let opens = read_opens();
    // The view turns and pulls back.
    for step in 1..=3 {
        a.camera.distance *= 1.2;
        a.camera.yaw += 0.1 * step as f64;
        let _ = draw(&mut a, &ctx, size, vec![]);
        assert!(packed(&a, id));
    }
    assert_eq!(read_opens(), opens, "the view turning opened nothing");
    // The item moves (a command): a small mesh is built again at its new
    // place (big ones are drawn through a matrix, `own_space`), opened
    // once for it and given back.
    let mut placed = a.editor.scene.item(id).unwrap().transform.clone();
    placed.translation = glam::DVec3::new(1., 0., 0.);
    a.run(Command::ItemTransform {
        item: id,
        transform: placed,
    });
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, size, vec![]);
    }
    assert!(packed(&a, id));
    assert!(read_opens() <= opens + 1, "built once at its new place");
    let opens = read_opens();
    // Another item comes and goes.
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::Camera,
    ));
    a.run(Command::Undo);
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, size, vec![]);
    }
    assert!(packed(&a, id));
    assert_eq!(read_opens(), opens, "nothing opened it again");
    // The pointer moving over it (Item mode's rollover) builds its picking
    // surface once; the open copy goes back after that frame.
    let centre = a.viewport_rect.center();
    for step in 0..4 {
        let at = centre + vec2(3. * step as f32, 0.);
        let _ = draw(&mut a, &ctx, size, vec![Event::PointerMoved(at)]);
        assert!(packed(&a, id));
    }
    assert!(
        read_opens() <= opens + 1,
        "picked from a surface built once"
    );
    // A Move drag of the item: placed through a matrix while it lasts.
    a.run(Command::SelectItem(Some(id)));
    a.activate(Tool::Move);
    let _ = draw(&mut a, &ctx, size, vec![]);
    let r = a.viewport_rect;
    let start = (0..60)
        .flat_map(|y| (0..90).map(move |x| (x, y)))
        .map(|(x, y)| r.left_top() + vec2(x as f32 * 10. + 5., y as f32 * 10. + 5.))
        .find(|&p| a.handle_hit(p, r).is_some())
        .expect("a Move handle");
    let pressed = vec![
        Event::PointerMoved(start),
        crate::tests::pointer(start, true, Modifiers::NONE),
    ];
    let _ = draw(&mut a, &ctx, size, pressed);
    let opens = read_opens();
    for step in 1..=6 {
        let at = start + vec2(4. * step as f32, -3. * step as f32);
        let _ = draw(&mut a, &ctx, size, vec![Event::PointerMoved(at)]);
    }
    assert_eq!(read_opens(), opens, "the drag's frames opened nothing");
    assert!(packed(&a, id));
    let item = a.editor.scene.item(id).unwrap();
    assert_eq!(
        a.resident_cache.drawn_triangles(item),
        triangles,
        "still drawn from what was built"
    );
}
