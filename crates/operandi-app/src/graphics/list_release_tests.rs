//! The viewport gives an item's built lists back once the graphics card
//! holds them (gpu_scene.rs `Resident::release`; big-scene-perf,
//! 2026-11-29): the item then draws from the card's copy alone. These run
//! the whole frame on a real (headless) card; the keeping rules are tested
//! without one in gpu_scene.rs.
use crate::*;

/// Two boxes side by side: the first not selected, the second the active
/// mesh.
fn two_boxes(a: &mut Operandi) -> (u64, u64) {
    let mut ids = Vec::new();
    for x in [-1., 1.] {
        a.run(Command::NewMesh);
        let mut mesh = operandi_core::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
        for v in &mut mesh.vertices {
            v.x += x;
        }
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = mesh.into();
        ids.push(item.id);
    }
    assert_eq!(a.editor.scene.shown_active_meshes(), vec![ids[1]]);
    (ids[0], ids[1])
}

#[test]
fn an_item_nobody_edits_gives_its_lists_back_and_still_draws() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let (first, second) = two_boxes(&mut a);
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    let picture = |a: &mut Operandi| {
        crate::tests::draw(a, &ctx, vec2(900., 600.), vec![]);
        a.viewport_gpu.as_ref().unwrap().read_views().remove(0).2
    };
    let differing = |p: &[u8], q: &[u8]| {
        let (p, q) = (p.as_chunks::<4>().0, q.as_chunks::<4>().0);
        p.iter().zip(q).filter(|(p, q)| p != q).count()
    };
    picture(&mut a);
    let released = |a: &Operandi, id| a.resident_cache.geometry(id).unwrap().released;
    assert!(released(&a, first), "its lists went back after the upload");
    assert!(!released(&a, second), "the active mesh keeps its lists");
    assert_eq!(a.resident_cache.bytes(), {
        let g = a.resident_cache.geometry(second).unwrap();
        g.bytes()
    });
    // Later frames draw it from the card: nothing built, the same picture.
    let builds = a.resident_cache.builds();
    let before = picture(&mut a);
    let after = picture(&mut a);
    assert_eq!(a.resident_cache.builds(), builds);
    assert_eq!(differing(&before, &after), 0);
    // And it is in the picture: hiding it changes a box's worth of pixels.
    let hide = |a: &mut Operandi, hidden: bool| {
        let item = a.editor.scene.items.iter_mut().find(|i| i.id == first);
        item.unwrap().visible = !hidden;
    };
    hide(&mut a, true);
    let without = picture(&mut a);
    assert!(
        differing(&before, &without) > 2_000,
        "the released item wasn't drawn: {} pixels",
        differing(&before, &without)
    );
    // Shown again: built again (it left the card), released again.
    hide(&mut a, false);
    picture(&mut a);
    let shown = picture(&mut a);
    assert!(released(&a, first));
    assert!(differing(&before, &shown) < 50);

    // The first edit of it finds no lists to patch: one build, then kept
    // while it is the active mesh, so the next edit patches.
    a.editor.scene.select_item(Some(first));
    picture(&mut a);
    let (builds, patches) = (a.resident_cache.builds(), a.resident_cache.patches());
    let lift = |a: &mut Operandi| {
        let item = a.editor.scene.active_mut().unwrap();
        let mut mesh = (*item.mesh).clone();
        mesh.vertices[0].y += 0.1;
        item.mesh = mesh.into();
    };
    lift(&mut a);
    picture(&mut a);
    assert_eq!(
        (a.resident_cache.builds(), a.resident_cache.patches()),
        (builds + 1, patches)
    );
    assert!(!released(&a, first));
    lift(&mut a);
    picture(&mut a);
    assert_eq!(
        (a.resident_cache.builds(), a.resident_cache.patches()),
        (builds + 1, patches + 1)
    );
}

#[test]
fn a_new_card_gets_released_items_built_again() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let (first, _) = two_boxes(&mut a);
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    let picture = |a: &mut Operandi| {
        crate::tests::draw(a, &ctx, vec2(900., 600.), vec![]);
        a.viewport_gpu.as_ref().unwrap().read_views().remove(0).2
    };
    picture(&mut a);
    let before = picture(&mut a);
    assert!(a.resident_cache.geometry(first).unwrap().released);
    let builds = a.resident_cache.builds();
    // The card is made anew: it holds nothing, and the first item's lists
    // are gone, so it is built again.
    let state = crate::performance_tests::headless_gpu().expect("a second device");
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    let again = picture(&mut a);
    assert_eq!(a.resident_cache.builds(), builds + 1);
    picture(&mut a);
    assert_eq!(a.resident_cache.builds(), builds + 1);
    let most = before.iter().zip(&again).map(|(p, q)| p.abs_diff(*q)).max();
    assert!(most <= Some(2), "pictures differ by {most:?}/255");
}
