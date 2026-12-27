//! Displacement in render snapshots: the renderers of the kits get
//! triangles that are already split and moved.
use super::*;
use operandi_core::evaluate::Purpose;
use operandi_core::render_snapshot::Snapshot;
use operandi_core::{Mesh, displaced_mesh};
use std::sync::Arc;

fn view() -> View {
    View::perspective(DVec3::new(0., 1., 8.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4)
}

fn copies(name: &str) -> (Scene, Vec<RenderMesh>) {
    let image = std::env::temp_dir().join(format!("oc-displaced-{name}-{}", std::process::id()));
    let mut e = snapshot_tests::busy_scene(&image);
    e.scene.render.subdivide = false;
    let scene = e.evaluated(Purpose::Final).into_owned();
    let _ = std::fs::remove_file(&image);
    let meshes = scene_meshes(&scene).unwrap();
    (scene, meshes)
}

/// `meshes`' snapshot, with `height` as the displacement of those that
/// have copies.
fn displaced(scene: &Scene, meshes: &mut [RenderMesh], height: &Expr, rate: f32) -> Snapshot {
    for m in meshes.iter_mut().filter(|m| m.transform.is_some()) {
        Arc::make_mut(m.principled.as_mut().unwrap()).displacement = Some(height.clone());
    }
    let mut settings = final_settings(scene, 640, 480, view(), &[]);
    settings.dicing.rate = rate;
    snapshot::snapshot(scene, meshes, &settings, &["combined".to_owned()])
}

fn copies_sent(s: &Snapshot) -> usize {
    s.instances.iter().map(|i| i.transforms.0.len()).sum()
}

#[test]
fn a_displaced_surface_arrives_split_and_moved() {
    let (scene, mut meshes) = copies("moved");
    let plain = displaced_none(&scene, &meshes);
    let s = displaced(&scene, &mut meshes, &Expr::scalar(0.1), 1.);
    // Copies still share one mesh.
    assert_eq!(copies_sent(&s), copies_sent(&plain));
    assert_eq!(s.meshes.len(), plain.meshes.len());
    let at = s.instances[0].prototype;
    let (before, after) = (&plain.meshes[at], &s.meshes[at]);
    assert!(after.triangles.0.len() > before.triangles.0.len() * 4);
    assert_eq!(
        after.corner_normals.as_ref().unwrap().0.len(),
        after.triangles.0.len() * 3
    );
    assert_eq!(after.smooth.0.len(), after.triangles.0.len());
    let reach = |m: &operandi_core::render_snapshot::Mesh| {
        m.positions.0.iter().map(|p| p[0]).fold(f32::MIN, f32::max)
    };
    assert!((reach(after) - reach(before) - 0.1).abs() < 1e-5);
    assert_eq!(after.transform, before.transform);
    assert_eq!(after.object_id, before.object_id);
    // The rest is as it was, and the flat material has nothing left out.
    let others = |s: &Snapshot| -> Vec<usize> {
        let k = s.meshes.iter().enumerate().filter(|(k, _)| *k != at);
        k.map(|(_, m)| m.triangles.0.len()).collect()
    };
    assert_eq!(others(&s), others(&plain));
    assert!(
        !s.notes.iter().any(|n| n.contains("Displace")),
        "{:?}",
        s.notes
    );
}

fn displaced_none(scene: &Scene, meshes: &[RenderMesh]) -> Snapshot {
    let settings = final_settings(scene, 640, 480, view(), &[]);
    snapshot::snapshot(scene, meshes, &settings, &["combined".to_owned()])
}

#[test]
fn a_height_that_depends_on_the_place_gives_every_copy_its_own_mesh() {
    let (scene, mut meshes) = copies("place");
    let plain = displaced_none(&scene, &meshes);
    let height = Expr::times(Expr::DistanceTo([0., 0., 0.]), Expr::scalar(0.1));
    assert!(!displaced_mesh::same_on_every_copy(&height));
    let s = displaced(&scene, &mut meshes, &height, 1.);
    assert_eq!(copies_sent(&s), 0);
    assert_eq!(s.meshes.len(), plain.meshes.len() + copies_sent(&plain));
}

#[test]
fn a_finer_dicing_rate_makes_more_triangles() {
    let count = |rate: f32| -> usize {
        let (scene, mut meshes) = copies("rate");
        let s = displaced(&scene, &mut meshes, &Expr::scalar(0.1), rate);
        s.meshes.iter().map(|m| m.triangles.0.len()).sum()
    };
    assert!(count(1.) > count(4.) * 4);
}

#[test]
fn a_rate_that_would_not_fit_in_memory_is_coarser_and_says_so() {
    let (scene, mut meshes) = copies("budget");
    let s = displaced(&scene, &mut meshes, &Expr::scalar(0.1), 0.001);
    let made: usize = s.meshes.iter().map(|m| m.triangles.0.len()).sum();
    assert!(made < 12_000_000, "{made}");
    assert!(
        s.notes.iter().any(|n| n.starts_with("Displaced surfaces")),
        "{:?}",
        s.notes
    );
}

#[test]
fn a_live_view_keeps_its_triangles_when_the_camera_moves() {
    use operandi_core::shader_tree::{NewLayer, NodeKind, TextureEffect, TextureSource};
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    let id = scene.shader_tree.add(NewLayer::Constant, Some(4)).unwrap();
    let mut node = scene.shader_tree.get(id).unwrap().clone();
    if let NodeKind::Texture(t) = &mut node.kind {
        t.effect = TextureEffect::Displacement;
        t.source = TextureSource::Constant {
            color: [0.; 3],
            value: 0.5,
        };
    }
    scene.shader_tree.replace(node).unwrap();
    let mut far = view();
    far.position *= 50.;
    let near = snapshot::live(&scene, view(), 640, 480).unwrap();
    let far = snapshot::live(&scene, far, 640, 480).unwrap();
    assert!(near.meshes[0].triangles.0.len() > 1000);
    assert_eq!(near.meshes, far.meshes);
}
