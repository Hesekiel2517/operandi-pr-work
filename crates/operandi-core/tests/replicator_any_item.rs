//! Any Item Type on an Instancer (Replicators 2.0, RP2-Q08, provisional).
//! Acceptance criteria:
//!
//! 1. Off (the default), a group holding a mesh and a light copies only
//!    the mesh, as before.
//! 2. On, a light Prototype makes one light per point in the evaluated
//!    scene, at the points; a group's light and mesh members are both
//!    picked.
//! 3. A plain locator Prototype with Hierarchy copies the locator with its
//!    children under each copy.
//! 4. Saves (version 97 only when on), reopens, undoes and redoes.
//! 5. Freezing makes real light items.
//! 6. An Instancer, generator or Push Apart is never copied.
use glam::DVec3;
use operandi_core::camera_light::LightKind;
use operandi_core::evaluate::Purpose;
use operandi_core::item_list::AddItemKind;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

fn add(e: &mut Editor, kind: AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// Three points along X, 2 m apart.
fn cloud() -> Mesh {
    Mesh {
        vertices: vec![DVec3::ZERO, DVec3::new(2., 0., 0.), DVec3::new(4., 0., 0.)],
        ..Default::default()
    }
}

struct Ids {
    cloud: u64,
    light: u64,
    mesh: u64,
    group: u64,
    rep: u64,
}

/// A point cloud, a point light and a box under a group locator, and an
/// Instancer on the cloud copying the light.
fn scene() -> (Editor, Ids) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let cloud_id = e.scene.active().unwrap().id;
    e.scene.item_mut(cloud_id).unwrap().mesh = cloud().into();
    let group = add(&mut e, AddItemKind::GroupLocator);
    let light = add(&mut e, AddItemKind::Light(LightKind::Point));
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = e.scene.active().unwrap().id;
    e.scene.item_mut(mesh).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    for child in [light, mesh] {
        e.scene.item_mut(child).unwrap().parent = Some(group);
    }
    let rep = add(&mut e, AddItemKind::Replicator);
    set(
        &mut e,
        rep,
        Replicator {
            point_source: cloud_id,
            prototype: light,
            any_item: true,
            ..Default::default()
        },
    )
    .unwrap();
    e.history.undo.clear();
    (
        e,
        Ids {
            cloud: cloud_id,
            light,
            mesh,
            group,
            rep,
        },
    )
}

fn set(e: &mut Editor, rep: u64, s: Replicator) -> Result<()> {
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
}

fn settings(e: &Editor, rep: u64) -> Replicator {
    e.scene
        .item(rep)
        .unwrap()
        .replicator
        .as_deref()
        .unwrap()
        .clone()
}

/// The evaluated copies of `rep`: (is a light, world position).
fn shown(e: &Editor, rep: u64) -> Vec<(bool, DVec3)> {
    let s = e.evaluated(Purpose::Final);
    let mut out: Vec<(bool, DVec3)> = s
        .items
        .iter()
        .filter(|i| replicator::copy_replicator(i.id) == Some(rep))
        .map(|i| {
            (
                i.light.is_some(),
                s.world_matrix(i.id).unwrap().w_axis.truncate(),
            )
        })
        .collect();
    out.sort_by(|a, b| (a.1.x, a.0).partial_cmp(&(b.1.x, b.0)).unwrap());
    out
}

#[test]
fn off_by_default_a_group_copies_only_its_meshes() {
    let (mut e, ids) = scene();
    let mut s = settings(&e, ids.rep);
    s.any_item = false;
    s.prototype = ids.group;
    set(&mut e, ids.rep, s).unwrap();
    let made = replicator::copies(&e.scene, ids.rep, false);
    assert_eq!(made.len(), 3);
    assert!(made.iter().all(|c| c.source == ids.mesh));
    // A light Prototype alone copies nothing.
    let mut s = settings(&e, ids.rep);
    s.prototype = ids.light;
    set(&mut e, ids.rep, s).unwrap();
    assert!(replicator::copies(&e.scene, ids.rep, false).is_empty());
    assert!(!Replicator::default().any_item);
}

#[test]
fn a_light_prototype_makes_a_light_per_point() {
    let (e, ids) = scene();
    let got = shown(&e, ids.rep);
    assert_eq!(got.len(), 3);
    for (k, (light, p)) in got.iter().enumerate() {
        assert!(light, "copy {k} is a light");
        assert!(p.distance(DVec3::new(2. * k as f64, 0., 0.)) < 1e-9, "{p}");
    }
    assert_eq!(replicator::light_copies(&e.scene, ids.rep), 3);
}

#[test]
fn a_group_picks_lights_and_meshes() {
    let (mut e, ids) = scene();
    let more: Vec<DVec3> = (0..40).map(|k| DVec3::new(k as f64, 0., 0.)).collect();
    e.scene.item_mut(ids.cloud).unwrap().mesh = Mesh {
        vertices: more,
        ..Default::default()
    }
    .into();
    let mut s = settings(&e, ids.rep);
    s.prototype = ids.group;
    set(&mut e, ids.rep, s).unwrap();
    let made = replicator::copies(&e.scene, ids.rep, false);
    assert_eq!(made.len(), 40);
    let lights = made.iter().filter(|c| c.source == ids.light).count();
    let meshes = made.iter().filter(|c| c.source == ids.mesh).count();
    assert!(lights > 5 && meshes > 5, "{lights} lights, {meshes} meshes");
    assert_eq!(lights + meshes, 40);
}

#[test]
fn a_locator_prototype_with_hierarchy_copies_its_children() {
    let (mut e, ids) = scene();
    let locator = add(&mut e, AddItemKind::Locator);
    e.scene.item_mut(ids.mesh).unwrap().parent = Some(locator);
    let mut s = settings(&e, ids.rep);
    s.prototype = locator;
    s.hierarchy = true;
    set(&mut e, ids.rep, s).unwrap();
    let ev = e.evaluated(Purpose::Final);
    let copies: Vec<&Item> = ev
        .items
        .iter()
        .filter(|i| replicator::copy_replicator(i.id) == Some(ids.rep))
        .collect();
    let locators: Vec<u64> = copies
        .iter()
        .filter(|i| i.is_plain_locator())
        .map(|i| i.id)
        .collect();
    assert_eq!(locators.len(), 3);
    let children = copies
        .iter()
        .filter(|i| i.is_mesh() && i.parent.is_some_and(|p| locators.contains(&p)))
        .count();
    assert_eq!(children, 3, "each locator copy holds a box");
}

#[test]
fn any_item_saves_reopens_undoes_and_redoes() {
    let (mut e, ids) = scene();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 97);
    assert_eq!(persistence::decode(&bytes).unwrap(), e.scene);
    let mut s = settings(&e, ids.rep);
    s.any_item = false;
    set(&mut e, ids.rep, s).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(doc["version"].as_u64().unwrap() < 97);
    assert!(!String::from_utf8_lossy(&bytes).contains("any_item"));
    e.dispatch(Command::Undo).unwrap();
    assert!(settings(&e, ids.rep).any_item);
    e.dispatch(Command::Redo).unwrap();
    assert!(!settings(&e, ids.rep).any_item);
}

#[test]
fn freezing_makes_real_lights() {
    let (mut e, ids) = scene();
    let lights_before = e.scene.items.iter().filter(|i| i.light.is_some()).count();
    e.dispatch(Command::SelectItem(Some(ids.rep))).unwrap();
    e.dispatch(Command::FreezeReplicator).unwrap();
    let lights = e.scene.items.iter().filter(|i| i.light.is_some()).count();
    assert_eq!(lights, lights_before + 3);
}

#[test]
fn instancers_and_point_makers_are_never_copied() {
    let (mut e, ids) = scene();
    let generator = add(&mut e, AddItemKind::SurfaceGenerator);
    let push = add(&mut e, AddItemKind::PushApart);
    for (id, what) in [
        (ids.rep, "an Instancer"),
        (generator, "a generator"),
        (push, "a Push Apart"),
    ] {
        let item = e.scene.item(id).unwrap();
        assert!(!replicator::instanceable(item, true), "{what}");
    }
    assert!(replicator::instanceable(
        e.scene.item(ids.light).unwrap(),
        true
    ));
    assert!(!replicator::instanceable(
        e.scene.item(ids.light).unwrap(),
        false
    ));
}
