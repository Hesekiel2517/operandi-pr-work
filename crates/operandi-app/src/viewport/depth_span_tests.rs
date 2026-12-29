//! Orthographic views on small objects (Jason, 2026-12-29): hidden surfaces
//! showed through where they lay under about 0.1 mm behind what hides them.
use crate::camera::View;
use crate::tests::draw;
use crate::*;

const SIZE: egui::Vec2 = vec2(900., 600.);

/// Five plates in a stack, each a fiftieth of `width` thick and narrower
/// than the one below: every step is a thin edge right behind another.
fn stepped_block(width: f64) -> operandi_core::Mesh {
    let mut mesh = operandi_core::Mesh::default();
    for i in 0..5 {
        let (w, t) = (width * 0.85f64.powi(i), width * 0.02);
        let centre = DVec3::Y * (t * (f64::from(i) + 0.5));
        let plate = operandi_core::cube_geometry(centre, DVec3::new(w, t, w)).unwrap();
        let first = mesh.vertices.len() as u32;
        mesh.vertices.extend(plate.vertices.iter().copied());
        mesh.faces
            .extend(plate.faces.iter().cloned().map(|mut face| {
                face.vertices.iter_mut().for_each(|v| *v += first);
                face
            }));
    }
    mesh
}

fn add(a: &mut Operandi, mesh: operandi_core::Mesh, at: DVec3) -> u64 {
    a.run(Command::NewMesh);
    let item = a.editor.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    item.transform.translation = at;
    item.id
}

/// The block alone, seen in the free Orthographic view with its width
/// covering `share` of the view's height.
fn block_app(width: f64, share: f64) -> Operandi {
    let mut a = Operandi::empty();
    a.force_resident = true;
    add(&mut a, stepped_block(width), DVec3::ZERO);
    a.camera.view = View::Orthographic;
    a.camera.target = DVec3::Y * width * 0.05;
    a.display.settings.drawing.grid = false;
    a.camera.distance = width * a.camera.lens / share;
    a
}

/// The reach a view of `a` draws with.
fn reach(a: &mut Operandi) -> f64 {
    let ctx = Context::default();
    let snapshots = a.view_scene_snapshots(&ctx);
    a.view_depth_reach(&snapshots, false)
}

/// Every corner of every mesh of `a` is inside the depth buffer's range,
/// with the range `reach` gives.
fn all_drawn(a: &mut Operandi) -> bool {
    a.camera.depth_reach = reach(a);
    let (offset, range) = a.camera.ortho_depth();
    let (eye, _, _, forward) = a.camera.basis();
    a.camera.depth_reach = f64::INFINITY;
    let scene = &a.editor.scene;
    scene.items.iter().all(|item| {
        let world = scene.world_matrix(item.id).unwrap();
        item.mesh.vertices.iter().all(|v| {
            let z = (world.transform_point3(*v) - eye).dot(forward);
            (0. ..=1.).contains(&((z + offset) / range))
        })
    })
}

/// However far apart things are and however near the view is, nothing is
/// cut off, and the depth buffer never reaches further than it did.
#[test]
fn the_depth_range_holds_everything_shown() {
    for far in [0., 0.05, 3., 80., 500.] {
        for direction in [DVec3::X, DVec3::Z, DVec3::new(-1., -1., -1.)] {
            for distance in [1e-5, 0.02, 1., 6.9, 7.1, 5000.] {
                for view in [View::Orthographic, View::Top, View::Front, View::Right] {
                    let mut a = block_app(0.015, 1.);
                    add(&mut a, stepped_block(0.5), direction * far);
                    a.camera.view = view;
                    a.camera.distance = distance;
                    let usual = a.camera.ortho_slab();
                    assert!(all_drawn(&mut a), "{far} {direction} {distance} {view:?}");
                    a.camera.depth_reach = reach(&mut a);
                    assert!(a.camera.ortho_depth().1 <= usual.1);
                }
            }
        }
    }
}

/// An item moved, shown or hidden between two pictures changes the range;
/// turning and zooming the view does not walk the items again.
#[test]
fn the_depth_range_follows_the_scene_and_not_the_view() {
    let mut a = block_app(0.015, 1.);
    let near = reach(&mut a);
    assert!(near < 10., "{near}");
    let far = add(&mut a, stepped_block(0.5), DVec3::X * 100.);
    assert!(reach(&mut a) > 100. && all_drawn(&mut a));
    // Hidden (a hidden item still shows while it is selected).
    a.editor.scene.selection = Default::default();
    a.editor.scene.item_mut(far).unwrap().visible = false;
    assert_eq!(reach(&mut a), near);
    a.editor.scene.item_mut(far).unwrap().visible = true;
    a.editor
        .scene
        .item_mut(far)
        .unwrap()
        .transform
        .translation
        .x = 200.;
    assert!(reach(&mut a) > 200. && all_drawn(&mut a));
    let walks = a.resident_cache.orbit_items.depth.walks;
    for _ in 0..10 {
        a.camera.yaw += 0.1;
        a.camera.distance *= 0.9;
        reach(&mut a);
    }
    assert_eq!(a.resident_cache.orbit_items.depth.walks, walks);
}

/// The usual reach stays where the view is far out, in Perspective, and
/// for what has no points to measure; and a view leaves it as it was.
#[test]
fn the_usual_reach_stays_where_it_must() {
    let mut a = block_app(0.015, 1.);
    a.camera.distance = 8.;
    assert_eq!(reach(&mut a), f64::INFINITY);
    assert_eq!(a.resident_cache.orbit_items.depth.walks, 0);
    a.camera.distance = 0.02;
    a.camera.view = View::Perspective;
    assert_eq!(reach(&mut a), f64::INFINITY);
    a.camera.view = View::Orthographic;
    assert!(reach(&mut a).is_finite());
    let ctx = Context::default();
    crate::theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.camera.depth_reach, f64::INFINITY);
    // A scene of very many items isn't measured.
    let mut many = block_app(0.015, 1.);
    let item = many.editor.scene.items[0].clone();
    for id in 0..2000 {
        let mut copy = item.clone();
        copy.id = item.id + 1 + id;
        many.editor.scene.items.push(copy);
    }
    assert_eq!(reach(&mut many), f64::INFINITY);
    assert_eq!(many.resident_cache.orbit_items.depth.walks, 0);
    let volume = add(&mut a, operandi_core::Mesh::default(), DVec3::ZERO);
    a.editor.scene.item_mut(volume).unwrap().volume = Some(Default::default());
    assert_eq!(reach(&mut a), f64::INFINITY);
}

fn picture(a: &mut Operandi, state: &egui_wgpu::RenderState) -> ([u32; 2], Vec<u8>) {
    let ctx = Context::default();
    crate::theme::install(&ctx);
    a.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state.clone()));
    for _ in 0..3 {
        draw(a, &ctx, SIZE, vec![]);
    }
    let (_, size, pixels) = a.viewport_gpu.as_ref().unwrap().read_views().remove(0);
    (size, pixels)
}

/// A block a millimetre wide draws as one a thousand times its size does.
#[test]
fn a_tiny_block_draws_like_a_big_one_on_the_gpu() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    for width in [0.001, 0.015] {
        for share in [0.7, 4.] {
            let (_, small) = picture(&mut block_app(width, share), &state);
            let (_, big) = picture(&mut block_app(width * 1000., share), &state);
            let differ = small
                .chunks(4)
                .zip(big.chunks(4))
                .filter(|(p, q)| p.iter().zip(*q).any(|(a, b)| a.abs_diff(*b) > 12))
                .count();
            let part = differ as f64 / (small.len() / 4) as f64;
            println!("{width} m at {share}: {:.3}% differ", part * 100.);
            assert!(part < 0.002, "{width} m at {share}: {part}");
        }
    }
}
