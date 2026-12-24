//! Named point attributes and the Instance Set (Particles & Replicator
//! concept step 1, provisional). Acceptance criteria:
//!
//! 1. A point cloud's own vertex maps (one or three values a point) come
//!    into its point set as attributes under their own names.
//! 2. A `visible` value under 0.5 drops that point's copy.
//! 3. The Instance Set carries each shown copy's `color`, `time_offset`,
//!    `time_scale`, shading random and the stream's attributes.
//! 4. A cloud without such maps makes the same copies as before.
use glam::DVec3;
use operandi_core::duplication::instance_set::instance_set;
use operandi_core::duplication::point_set::{self, attr};
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

/// A 0.2 m box prototype.
fn proto(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    id
}

fn map(dimension: u8, values: Vec<Vec<f64>>) -> TypedMap {
    TypedMap {
        kind: if dimension == 1 { "weight1" } else { "vector3" }.into(),
        dimension,
        zero_default: false,
        points: values
            .into_iter()
            .enumerate()
            .map(|(v, x)| (v as u32, x))
            .collect(),
        corners: Vec::new(),
    }
}

/// A three-point cloud with `maps`, read by an Instancer of a box.
fn scene(maps: Vec<(&str, TypedMap)>) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let p = proto(&mut e);
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    let mut mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::new(2., 0., 0.)],
        ..Default::default()
    };
    for (name, m) in maps {
        mesh.attributes.typed_maps.insert(name.into(), m);
    }
    e.scene.item_mut(cloud).unwrap().mesh = mesh.into();
    e.dispatch(Command::AddItem(item_list::AddItemKind::Replicator))
        .unwrap();
    let rep = e.scene.selection.item.unwrap();
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: p,
            ..Default::default()
        }),
    })
    .unwrap();
    (e, cloud, rep)
}

#[test]
fn cloud_maps_become_attributes_visible_drops_copies_and_color_reaches_the_set() {
    let (e, cloud, rep) = scene(vec![
        (attr::VISIBLE, map(1, vec![vec![1.], vec![0.], vec![1.]])),
        (
            attr::COLOR,
            map(
                3,
                vec![vec![1., 0., 0.], vec![0., 1., 0.], vec![0., 0., 1.]],
            ),
        ),
    ]);
    let set = point_set::of_item(&e.scene, cloud, usize::MAX).unwrap();
    assert_eq!(set.number(attr::VISIBLE, 1), Some(0.));
    assert_eq!(set.vector(attr::COLOR, 2), Some(DVec3::Z));
    let copies: Vec<u64> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(copies, [0, 2], "the hidden point makes no copy");
    let shown = instance_set(&e.scene, rep, false);
    assert_eq!(shown.len(), 2);
    assert_eq!(shown.color(1), Some(DVec3::Z));
    assert_eq!(shown.randoms.len(), 2);
    assert!(shown.attributes.contains_key(attr::COLOR));
}

#[test]
fn time_attributes_reach_each_copy() {
    let (e, _, rep) = scene(vec![
        (
            attr::TIME_OFFSET,
            map(1, vec![vec![0.], vec![0.5], vec![1.]]),
        ),
        (attr::TIME_SCALE, map(1, vec![vec![1.], vec![2.], vec![1.]])),
    ]);
    let shown = instance_set(&e.scene, rep, false);
    let times: Vec<(f64, f64)> = shown
        .extras
        .iter()
        .map(|x| (x.time_offset, x.time_scale))
        .collect();
    assert_eq!(times, [(0., 1.), (0.5, 2.), (1., 1.)]);
    assert!(shown.extras[1].has_time());
}

#[test]
fn a_cloud_without_maps_makes_the_same_copies() {
    let (e, _, rep) = scene(Vec::new());
    let copies = replicator::copies(&e.scene, rep, false);
    assert_eq!(copies.len(), 3);
    let shown = instance_set(&e.scene, rep, false);
    assert!(shown.attributes.is_empty());
    assert!(
        shown
            .extras
            .iter()
            .all(|x| !x.has_time() && x.color.is_none())
    );
}
