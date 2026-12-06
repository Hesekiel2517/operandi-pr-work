//! Single-instance overrides and Detach Selected on an Instancer (RP2-Q10,
//! provisional). Acceptance criteria:
//!
//! 1. A hidden override drops only that copy; the others don't move.
//! 2. An offset moves only its copy, in the point's frame.
//! 3. A variant override shows the chosen member for that copy; a variant
//!    the Instancer can't pick is ignored.
//! 4. Every copy in the evaluated scene maps back to its instance id.
//! 5. Detach makes real items where the copies were, hides the copies,
//!    selects the new items, and is one undo step; empty picks are refused.
//! 6. Overrides save (version 97), reopen, undo and redo; a 0 scale is
//!    refused.
use glam::DVec3;
use operandi_core::duplication::instance_override::InstanceOverride;
use operandi_core::evaluate::Purpose;
use operandi_core::item_list::AddItemKind;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

fn add(e: &mut Editor, kind: AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

fn new_mesh(e: &mut Editor, mesh: Mesh) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    id
}

fn small_box() -> Mesh {
    Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0).unwrap()
}

struct Ids {
    a: u64,
    b: u64,
    rep: u64,
}

/// Three points along X, 2 m apart; a group holding boxes `a` and `b`; an
/// Instancer copying box `a`.
fn scene() -> (Editor, Ids) {
    let mut e = Editor::default();
    let cloud = new_mesh(
        &mut e,
        Mesh {
            vertices: vec![DVec3::ZERO, DVec3::new(2., 0., 0.), DVec3::new(4., 0., 0.)],
            ..Default::default()
        },
    );
    let group = add(&mut e, AddItemKind::GroupLocator);
    let a = new_mesh(&mut e, small_box());
    let b = new_mesh(&mut e, small_box());
    for child in [a, b] {
        e.scene.item_mut(child).unwrap().parent = Some(group);
    }
    let rep = add(&mut e, AddItemKind::Replicator);
    set(
        &mut e,
        rep,
        Replicator {
            point_source: cloud,
            prototype: a,
            ..Default::default()
        },
    )
    .unwrap();
    e.history.undo.clear();
    (e, Ids { a, b, rep })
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

fn with_override(e: &mut Editor, rep: u64, id: u64, o: InstanceOverride) -> Result<()> {
    let mut s = settings(e, rep);
    s.overrides.insert(id, o);
    set(e, rep, s)
}

/// (instance id, source, position) per copy.
fn placed(e: &Editor, rep: u64) -> Vec<(u64, u64, DVec3)> {
    let mut out: Vec<_> = replicator::copies(&e.scene, rep, false)
        .into_iter()
        .map(|c| (c.id, c.source, c.world.w_axis.truncate()))
        .collect();
    out.sort_by_key(|c| c.0);
    out
}

#[test]
fn hiding_a_copy_drops_only_that_copy() {
    let (mut e, ids) = scene();
    let before = placed(&e, ids.rep);
    assert_eq!(before.len(), 3);
    let hidden = before[1].0;
    with_override(
        &mut e,
        ids.rep,
        hidden,
        InstanceOverride {
            hidden: true,
            ..Default::default()
        },
    )
    .unwrap();
    let after = placed(&e, ids.rep);
    let expected: Vec<_> = before.into_iter().filter(|c| c.0 != hidden).collect();
    assert_eq!(after, expected);
}

#[test]
fn an_offset_moves_only_its_copy() {
    let (mut e, ids) = scene();
    let before = placed(&e, ids.rep);
    let moved = before[0].0;
    with_override(
        &mut e,
        ids.rep,
        moved,
        InstanceOverride {
            offset: DVec3::new(0., 1., 0.),
            ..Default::default()
        },
    )
    .unwrap();
    let after = placed(&e, ids.rep);
    for (b, a) in before.iter().zip(&after) {
        let want = if b.0 == moved {
            b.2 + DVec3::new(0., 1., 0.)
        } else {
            b.2
        };
        assert!(a.2.distance(want) < 1e-9, "{a:?} vs {want:?}");
    }
}

#[test]
fn a_variant_override_shows_the_chosen_member() {
    let (mut e, ids) = scene();
    let group = e.scene.item(ids.a).unwrap().parent.unwrap();
    let mut s = settings(&e, ids.rep);
    s.prototype = group;
    set(&mut e, ids.rep, s).unwrap();
    let first = placed(&e, ids.rep)[0].0;
    for want in [ids.a, ids.b] {
        with_override(
            &mut e,
            ids.rep,
            first,
            InstanceOverride {
                variant: Some(want),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(placed(&e, ids.rep)[0].1, want);
    }
    // A prototype of one mesh can't pick `b`: the override is ignored.
    let mut s = settings(&e, ids.rep);
    s.prototype = ids.a;
    set(&mut e, ids.rep, s).unwrap();
    assert_eq!(placed(&e, ids.rep)[0].1, ids.a);
}

#[test]
fn every_shown_copy_maps_back_to_its_instance_id() {
    let (e, ids) = scene();
    let ev = e.evaluated(Purpose::Final);
    let mut found: Vec<u64> = ev
        .items
        .iter()
        .filter(|i| replicator::copy_replicator(i.id) == Some(ids.rep))
        .filter_map(|i| replicator::copy_instance(&e.scene, i.id, false))
        .collect();
    found.sort();
    let want: Vec<u64> = placed(&e, ids.rep).iter().map(|c| c.0).collect();
    assert_eq!(found, want);
    assert_eq!(replicator::copy_instance(&e.scene, ids.a, false), None);
}

#[test]
fn detach_makes_real_items_and_hides_the_copies() {
    let (mut e, ids) = scene();
    let before = placed(&e, ids.rep);
    let items_before = e.scene.items.len();
    let picked = vec![before[0].0, before[2].0];
    e.dispatch(Command::DetachInstances {
        item: ids.rep,
        ids: picked,
    })
    .unwrap();
    assert_eq!(e.scene.items.len(), items_before + 2);
    let left = placed(&e, ids.rep);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, before[1].0);
    // The new items sit where the copies were and are selected.
    let mut selected: Vec<u64> = e.scene.selection.item.into_iter().collect();
    selected.extend(e.scene.selection.also.iter().copied());
    assert_eq!(selected.len(), 2);
    for (id, at) in selected.iter().zip([before[0].2, before[2].2]) {
        let world = e.scene.world_matrix(*id).unwrap().w_axis.truncate();
        assert!(world.distance(at) < 1e-9, "{world:?} vs {at:?}");
        assert!(replicator::copy_replicator(*id).is_none());
    }
    let names: std::collections::BTreeSet<_> = selected
        .iter()
        .map(|id| e.scene.item(*id).unwrap().name.clone())
        .collect();
    assert_eq!(names.len(), 2, "detached items get their own names");
    // One undo step.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), items_before);
    assert_eq!(placed(&e, ids.rep), before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.items.len(), items_before + 2);
    // Nothing picked, or ids the Instancer doesn't have: refused.
    for bad in [vec![], vec![999_999]] {
        assert!(
            e.dispatch(Command::DetachInstances {
                item: ids.rep,
                ids: bad,
            })
            .is_err()
        );
    }
    assert_eq!(e.scene.items.len(), items_before + 2);
}

#[test]
fn overrides_save_reopen_undo_redo_and_refuse_bad_values() {
    let (mut e, ids) = scene();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_ne!(doc["version"], 97, "no overrides, no new version");
    let id = placed(&e, ids.rep)[1].0;
    let o = InstanceOverride {
        offset: DVec3::new(0.5, 0., 0.),
        rotation: DVec3::new(0., 45., 0.),
        scale: DVec3::splat(2.),
        ..Default::default()
    };
    with_override(&mut e, ids.rep, id, o.clone()).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 97);
    assert_eq!(persistence::decode(&bytes).unwrap(), e.scene);
    e.dispatch(Command::Undo).unwrap();
    assert!(settings(&e, ids.rep).overrides.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(settings(&e, ids.rep).overrides.get(&id), Some(&o));
    let bad = InstanceOverride {
        scale: DVec3::new(1., 0., 1.),
        ..Default::default()
    };
    assert!(with_override(&mut e, ids.rep, id, bad).is_err());
    assert_eq!(settings(&e, ids.rep).overrides.get(&id), Some(&o));
}
