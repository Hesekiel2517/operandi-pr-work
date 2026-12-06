//! Surface as a Replicator's Point Source (RP-Q3, provisional).
//! Acceptance criteria:
//!
//! 1. Surface mode on two 2 x 2 m quads at Spacing 0.1 m: about 800
//!    copies, every one on a quad, its Y axis along the normal (Align to
//!    Normal on), its own random rotation still applied on top.
//! 2. A smaller Spacing keeps every copy already there and adds more.
//! 3. Moving one polygon's points leaves the copies on the other polygon
//!    as they were, also their ids in the evaluated scene.
//! 4. Vertices stays the default: an Instancer that never used Surface
//!    saves exactly as before; Surface settings save, reopen, undo and
//!    redo.
//! 5. A Spacing of 0, below the minimum or not a number is refused.
//! 6. A Point Source without polygons makes no copies in Surface mode.
//! 7. The panel's count agrees with the copies made.
use glam::{DMat4, DVec3};
use operandi_core::evaluate::Purpose;
use operandi_core::replicator::{self, Replicator, SourceMode};
use operandi_core::*;
use std::collections::BTreeMap;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// Two 2 x 2 m quads on the ground, side by side along X: A from x 0 to 2,
/// B from 2 to 4 (points 4 and 5 are B's alone).
fn ground() -> Mesh {
    Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(0., 0., 2.),
            DVec3::new(2., 0., 2.),
            DVec3::new(2., 0., 0.),
            DVec3::new(4., 0., 2.),
            DVec3::new(4., 0., 0.),
        ],
        faces: vec![face(&[0, 1, 2, 3]), face(&[3, 2, 4, 5])].into(),
        ..Default::default()
    }
}

/// A prototype box, the ground and an Instancer spreading the box over
/// the ground's surface. Returns (editor, instancer, ground).
fn scene() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    e.scene.item_mut(proto).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.05), 0)
        .unwrap()
        .into();
    e.dispatch(Command::NewMesh).unwrap();
    let ground_id = e.scene.active().unwrap().id;
    e.scene.item_mut(ground_id).unwrap().mesh = ground().into();
    e.dispatch(Command::AddItem(item_list::AddItemKind::Replicator))
        .unwrap();
    let rep = e
        .scene
        .items
        .iter()
        .find(|i| i.replicator.is_some())
        .unwrap()
        .id;
    let settings = Replicator {
        point_source: ground_id,
        prototype: proto,
        source_mode: SourceMode::Surface,
        ..Default::default()
    };
    set(&mut e, rep, settings).unwrap();
    e.history.undo.clear();
    (e, rep, ground_id)
}

fn settings(e: &Editor, rep: u64) -> Replicator {
    (**e.scene.item(rep).unwrap().replicator.as_ref().unwrap()).clone()
}

fn set(e: &mut Editor, rep: u64, s: Replicator) -> Result<()> {
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(s),
    })
}

fn by_id(e: &Editor, rep: u64) -> BTreeMap<u64, DMat4> {
    replicator::copies(&e.scene, rep, false)
        .into_iter()
        .map(|c| (c.id, c.world))
        .collect()
}

#[test]
fn surface_mode_spreads_copies_over_the_polygons() {
    let (e, rep, _) = scene();
    let copies = by_id(&e, rep);
    // 8 m² at one copy per 0.01 m².
    assert!(
        (740..=860).contains(&copies.len()),
        "{} copies for 8 m² at 0.1 m",
        copies.len()
    );
    let normal = ground().normal(0).normalize();
    for m in copies.values() {
        let p = m.w_axis.truncate();
        assert!(p.y.abs() < 1e-9, "on the ground: {p}");
        assert!(
            (0.0..=4.).contains(&p.x) && (0.0..=2.).contains(&p.z),
            "{p}"
        );
        let y = m.y_axis.truncate().normalize();
        assert!(y.dot(normal) > 1. - 1e-9, "Y along the normal: {y}");
    }
    // Both quads get about half.
    let on_a = copies.values().filter(|m| m.w_axis.x < 2.).count();
    assert!((330..=470).contains(&on_a), "{on_a} on A");
}

#[test]
fn random_rotation_spins_copies_about_the_normal() {
    let (mut e, rep, _) = scene();
    let mut s = settings(&e, rep);
    s.random_rotation = DVec3::new(0., 180., 0.);
    set(&mut e, rep, s).unwrap();
    let normal = ground().normal(0).normalize();
    let copies = by_id(&e, rep);
    let mut x_axes = std::collections::BTreeSet::new();
    for m in copies.values() {
        assert!(m.y_axis.truncate().normalize().dot(normal) > 1. - 1e-9);
        let x = m.x_axis.truncate();
        x_axes.insert(((x.x * 100.).round() as i64, (x.z * 100.).round() as i64));
    }
    assert!(x_axes.len() > 50, "copies face many ways on the surface");
}

#[test]
fn align_to_normal_off_keeps_copies_upright_in_the_source_space() {
    let (mut e, rep, ground_id) = scene();
    // Tip the ground on its side: aligned copies follow, unaligned don't.
    e.scene.item_mut(ground_id).unwrap().transform.rotation =
        DVec3::new(0., 0., 90f64.to_radians());
    let tipped_normal = e
        .scene
        .world_matrix(ground_id)
        .unwrap()
        .transform_vector3(ground().normal(0))
        .normalize();
    let aligned = by_id(&e, rep);
    assert!(
        aligned
            .values()
            .all(|m| m.y_axis.truncate().normalize().dot(tipped_normal) > 1. - 1e-9)
    );
    let mut s = settings(&e, rep);
    s.align_to_normal = false;
    set(&mut e, rep, s).unwrap();
    let plain = by_id(&e, rep);
    assert_eq!(
        plain.keys().collect::<Vec<_>>(),
        aligned.keys().collect::<Vec<_>>(),
        "same places"
    );
    let world = e.scene.world_matrix(ground_id).unwrap();
    for (id, m) in &plain {
        assert!(m.w_axis.abs_diff_eq(aligned[id].w_axis, 1e-9));
        // Only the ground's own rotation turns them.
        let expect = world.transform_vector3(DVec3::Y);
        assert!(m.y_axis.truncate().abs_diff_eq(expect, 1e-9));
    }
}

#[test]
fn a_smaller_spacing_keeps_the_copies_already_there() {
    let (mut e, rep, _) = scene();
    let mut s = settings(&e, rep);
    s.surface_spacing = 0.2;
    s.random_scale = DVec3::splat(30.);
    set(&mut e, rep, s.clone()).unwrap();
    let coarse = by_id(&e, rep);
    s.surface_spacing = 0.1;
    set(&mut e, rep, s).unwrap();
    let fine = by_id(&e, rep);
    assert!(fine.len() > coarse.len() * 3);
    for (id, m) in &coarse {
        assert_eq!(fine.get(id), Some(m), "copy {id} kept");
    }
}

#[test]
fn editing_one_polygon_leaves_the_other_polygons_copies() {
    let (mut e, rep, ground_id) = scene();
    let shown = |e: &Editor| -> BTreeMap<u64, DMat4> {
        let s = e.evaluated(Purpose::Final);
        s.items
            .iter()
            .filter(|i| replicator::copy_replicator(i.id) == Some(rep))
            .map(|i| (i.id, s.world_matrix(i.id).unwrap()))
            .collect()
    };
    let before = by_id(&e, rep);
    let shown_before = shown(&e);
    assert_eq!(shown_before.len(), before.len());
    // Lift B's own two points.
    let mut mesh = ground();
    mesh.vertices[4].y = 1.;
    mesh.vertices[5].y = 1.;
    e.scene.item_mut(ground_id).unwrap().mesh = mesh.into();
    let after = by_id(&e, rep);
    let on_a: Vec<_> = before.iter().filter(|(_, m)| m.w_axis.x < 2.).collect();
    assert!(!on_a.is_empty());
    for (id, m) in &on_a {
        assert_eq!(after.get(*id), Some(*m), "A's copy {id} as it was");
    }
    // The evaluated scene keeps A's copies under the same ids too.
    let shown_after = shown(&e);
    let a_shown: Vec<_> = shown_before
        .iter()
        .filter(|(_, m)| m.w_axis.x < 2.)
        .collect();
    assert_eq!(a_shown.len(), on_a.len());
    for (id, m) in a_shown {
        assert_eq!(shown_after.get(id), Some(m), "evaluated copy {id}");
    }
}

#[test]
fn vertices_stays_the_default_and_surface_settings_save_and_undo() {
    let (mut e, rep, _) = scene();
    // An Instancer that never used Surface writes none of its fields.
    let mut s = settings(&e, rep);
    s.source_mode = SourceMode::Vertices;
    set(&mut e, rep, s).unwrap();
    let text = String::from_utf8_lossy(&persistence::encode(&e.scene).unwrap()).into_owned();
    for field in ["source_mode", "surface_spacing", "align_to_normal"] {
        assert!(!text.contains(field), "{field} not written");
    }
    assert_eq!(Replicator::default().source_mode, SourceMode::Vertices);

    let mut s = settings(&e, rep);
    s.source_mode = SourceMode::Surface;
    s.surface_spacing = 0.25;
    s.align_to_normal = false;
    set(&mut e, rep, s.clone()).unwrap();
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.item(rep).unwrap().replicator.as_deref(), Some(&s));

    e.dispatch(Command::Undo).unwrap();
    assert_eq!(settings(&e, rep).source_mode, SourceMode::Vertices);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(settings(&e, rep), s);
}

#[test]
fn a_spacing_too_small_or_not_a_number_is_refused() {
    let (mut e, rep, _) = scene();
    let before = settings(&e, rep);
    for bad in [0., -1., 0.0005, f64::NAN, f64::INFINITY] {
        let mut s = before.clone();
        s.surface_spacing = bad;
        assert!(set(&mut e, rep, s).is_err(), "{bad} refused");
    }
    assert_eq!(settings(&e, rep), before);
}

#[test]
fn a_source_without_polygons_makes_no_copies() {
    let (mut e, rep, ground_id) = scene();
    let points = Mesh {
        vertices: ground().vertices,
        ..Default::default()
    };
    e.scene.item_mut(ground_id).unwrap().mesh = points.into();
    assert!(by_id(&e, rep).is_empty());
    assert_eq!(replicator::copies_left_out(&e.scene, rep), 0);
    assert!(
        e.evaluated(Purpose::Final)
            .items
            .iter()
            .all(|i| replicator::copy_replicator(i.id).is_none())
    );
}

#[test]
fn the_count_agrees_with_the_copies() {
    let (e, rep, ground_id) = scene();
    let s = settings(&e, rep);
    let n = replicator_surface::surface_count(
        &e.scene.item(ground_id).unwrap().mesh,
        s.surface_spacing,
        s.seed,
    );
    assert_eq!(n as usize, by_id(&e, rep).len());
    assert_eq!(replicator::copies_left_out(&e.scene, rep), 0);
    assert!(replicator::has_stable_ids(&e.scene, rep));
}
