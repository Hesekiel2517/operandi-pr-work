//! What an Instancer's copies do when their mesh's center moves
//! (duplication/replica_center.rs, CMC-02 to CMC-06, REPC-Q01).
//! Acceptance criteria:
//!
//! 1. By default a moved center shifts each copy by minus (its size × its
//!    turn × the move), the mesh stays (CMC-02), and nothing is stored.
//! 2. By default a turned center turns each copy the other way around its
//!    own point (CMC-03).
//! 3. Only the center as it is now counts: center first and copies after
//!    gives the same copies (CMC-04).
//! 4. With Keep Copies in Place on, a center edit leaves every copy where it
//!    is, also with Use Source Transforms on and a turned mesh; one undo
//!    step, and undo puts it all back.
//! 5. Turning it off drops what kept them in the same undo step.
//! 6. There and back leaves no kept matrix behind.
//! 7. Save and reopen keep the setting and the matrices, and the file says
//!    it needs the `replica_centers` scene feature. With the setting off a
//!    scene saves as before.
//! 8. Loading the Instancer from a preset, where every item gets a new id,
//!    shows the copies where they were saved.
use glam::{DMat3, DMat4, DVec3};
use operandi_core::duplication::generator::Generator;
use operandi_core::evaluate::Purpose;
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;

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

/// A 4 x 2 m quad on the ground.
fn ground() -> Mesh {
    Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(0., 0., 2.),
            DVec3::new(4., 0., 2.),
            DVec3::new(4., 0., 0.),
        ],
        faces: vec![face(&[0, 1, 2, 3])].into(),
        ..Default::default()
    }
}

fn add(e: &mut Editor, kind: item_list::AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// A 0.2 m box prototype, moved and turned, copied by an Instancer with
/// Keep Copies in Place on onto the points a Surface Generator spreads over
/// a ground quad.
fn scene(use_source_transforms: bool) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    let item = e.scene.item_mut(proto).unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    item.transform.translation = DVec3::new(-3.0, 1.0, 0.5);
    item.transform.rotation = DVec3::new(0.2, 0.7, 0.1);
    e.dispatch(Command::NewMesh).unwrap();
    let ground_id = e.scene.active().unwrap().id;
    e.scene.item_mut(ground_id).unwrap().mesh = ground().into();
    let generator = add(&mut e, item_list::AddItemKind::SurfaceGenerator);
    e.dispatch(Command::SetGenerator {
        item: generator,
        settings: Box::new(Generator {
            source: ground_id,
            spacing: 0.5,
            ..Default::default()
        }),
    })
    .unwrap();
    let rep = add(&mut e, item_list::AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: generator,
            prototype: proto,
            use_source_transforms,
            keep_copies_in_place: true,
            random_rotation: DVec3::new(0.0, 45.0, 0.0),
            ..Default::default()
        }),
    })
    .unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.history.undo.clear();
    (e, proto, rep)
}

fn run(e: &mut Editor, line: &str) {
    command_line::run_line(e, line)
        .expect("headless")
        .unwrap_or_else(|err| panic!("{line}: {err}"));
}

/// Every point of every copy (the copies' own points in the world) and of
/// the prototype itself.
fn shown(e: &Editor) -> Vec<DVec3> {
    let s = e.evaluated(Purpose::Final);
    let mut out = Vec::new();
    for i in &s.items {
        if replicator::copy_replicator(i.id).is_none() {
            continue;
        }
        let w = s.world_matrix(i.id).unwrap();
        out.extend(i.mesh.vertices.iter().map(|&p| w.transform_point3(p)));
    }
    assert!(out.len() > 8, "the generator made copies");
    out
}

fn proto_points(e: &Editor, proto: u64) -> Vec<DVec3> {
    let w = e.scene.world_matrix(proto).unwrap();
    let item = e.scene.item(proto).unwrap();
    item.mesh
        .vertices
        .iter()
        .map(|&p| w.transform_point3(p))
        .collect()
}

fn same(a: &[DVec3], b: &[DVec3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.abs_diff_eq(*q, 1e-7))
}

fn kept(e: &Editor, rep: u64) -> usize {
    let r = e.scene.item(rep).unwrap().replicator.as_deref().unwrap();
    r.center_offsets.len()
}

fn center(e: &Editor, proto: u64) -> DVec3 {
    e.scene.world_matrix(proto).unwrap().w_axis.truncate()
}

fn check_copies_stay(use_source_transforms: bool) {
    let (mut e, proto, rep) = scene(use_source_transforms);
    let (copies, points, was) = (shown(&e), proto_points(&e, proto), center(&e, proto));
    e.dispatch(Command::SelectItem(Some(proto))).unwrap();
    run(&mut e, "operandi.center.toBounds side:bottom");
    assert_eq!(e.history.undo.len(), 1, "one undo step");
    assert!(
        !center(&e, proto).abs_diff_eq(was, 1e-6),
        "the center moved"
    );
    assert!(
        same(&proto_points(&e, proto), &points),
        "the prototype stays"
    );
    assert!(same(&shown(&e), &copies), "every copy stays");
    assert_eq!(kept(&e, rep), 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(center(&e, proto).abs_diff_eq(was, 1e-9));
    assert_eq!(kept(&e, rep), 0);
    assert!(same(&shown(&e), &copies));
}

#[test]
fn a_center_edit_leaves_the_generators_copies_in_place() {
    check_copies_stay(false);
}

#[test]
fn copies_that_take_the_prototypes_turn_stay_in_place_too() {
    check_copies_stay(true);
}

fn settings(e: &Editor, rep: u64) -> Replicator {
    let item = e.scene.item(rep).unwrap();
    item.replicator.as_deref().unwrap().clone()
}

#[test]
fn turning_it_off_puts_the_copies_on_their_points_by_the_new_center() {
    let (mut e, proto, rep) = scene(false);
    let copies = shown(&e);
    e.dispatch(Command::SelectItem(Some(proto))).unwrap();
    run(&mut e, "operandi.center.toBounds side:bottom");
    let steps = e.history.undo.len();
    // The checkbox's line: the whole settings with only the box changed.
    let mut off = settings(&e, rep);
    off.keep_copies_in_place = false;
    let json = serde_json::to_string(&off).unwrap();
    let line = format!("operandi.replicator.set item:{rep} settings:{{{json}}}");
    run(&mut e, &line);
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(kept(&e, rep), 0);
    let moved = shown(&e);
    assert!(!same(&moved, &copies), "the copies moved");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(kept(&e, rep), 1);
    assert!(same(&shown(&e), &copies));
    // On again: nothing jumps, and the next edit is kept from here.
    e.dispatch(Command::Redo).unwrap();
    let line = format!(
        "operandi.replicator.set item:{rep} merge:true settings:{{{{\"keep_copies_in_place\":true}}}}"
    );
    run(&mut e, &line);
    assert!(same(&shown(&e), &moved));
    run(&mut e, "operandi.center.toBounds side:top");
    assert!(same(&shown(&e), &moved));
}

/// How each of [`points`]' three copies is turned (degrees around Y) and
/// sized: plain, scaled, scaled and turned.
const COPIES: [(f64, f64); 3] = [(0., 1.), (0., 1.612), (35., 1.612)];

fn vector_map(values: &[[f64; 3]]) -> TypedMap {
    TypedMap {
        kind: "vector3".into(),
        dimension: 3,
        zero_default: false,
        points: (0..).zip(values.iter().map(|v| v.to_vec())).collect(),
        corners: Vec::new(),
    }
}

/// A box at (-3, 1, 0.5) copied onto three points by an Instancer with the
/// default settings; without `make`, the points'
/// mesh comes back instead and there is no Instancer yet.
fn points(use_source_transforms: bool, make: bool) -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let proto = e.scene.active().unwrap().id;
    let item = e.scene.item_mut(proto).unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    item.transform.translation = DVec3::new(-3.0, 1.0, 0.5);
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    let mut mesh = Mesh {
        vertices: (0..3).map(|k| DVec3::new(2. * k as f64, 0., 1.)).collect(),
        ..Default::default()
    };
    for (name, value) in [
        (
            replicator::ROTATION_MAP,
            COPIES.map(|(turn, _)| [0., turn.to_radians(), 0.]),
        ),
        (replicator::SCALE_MAP, COPIES.map(|(_, size)| [size; 3])),
    ] {
        mesh.attributes
            .typed_maps
            .insert(name.into(), vector_map(&value));
    }
    e.scene.item_mut(cloud).unwrap().mesh = mesh.into();
    let rep = if make {
        instancer(&mut e, cloud, proto, use_source_transforms)
    } else {
        cloud
    };
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItem(Some(proto))).unwrap();
    e.history.undo.clear();
    (e, proto, rep)
}

fn instancer(e: &mut Editor, cloud: u64, proto: u64, use_source_transforms: bool) -> u64 {
    let rep = add(e, item_list::AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: cloud,
            prototype: proto,
            use_source_transforms,
            ..Default::default()
        }),
    })
    .unwrap();
    rep
}

/// Each copy's points in the world, copy by copy.
fn each_copy(e: &Editor) -> Vec<Vec<DVec3>> {
    let all = shown(e);
    assert_eq!(all.len(), 3 * 8);
    all.chunks(8).map(<[_]>::to_vec).collect()
}

/// A copy's size and turn.
fn shape(k: usize) -> DMat3 {
    let (turn, size) = COPIES[k];
    DMat3::from_rotation_y(turn.to_radians()) * size
}

/// Turns the selected mesh's center 40° around Y, in Center mode.
fn turn_center(e: &mut Editor) {
    e.dispatch(Command::Mode(Mode::Center)).unwrap();
    e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.delta = DVec3::Y * 40.;
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
}

#[test]
fn a_moved_center_shifts_each_copy_against_the_move() {
    let (mut e, proto, rep) = points(false, true);
    let (was, box_was, center_was) = (each_copy(&e), proto_points(&e, proto), center(&e, proto));
    run(&mut e, "operandi.center.toBounds side:bottom");
    let moved = center(&e, proto) - center_was;
    assert!(moved.length() > 0.05, "the center moved");
    assert!(same(&proto_points(&e, proto), &box_was), "the mesh stays");
    for (k, (now, was)) in each_copy(&e).iter().zip(&was).enumerate() {
        let shift = -(shape(k) * moved);
        let want: Vec<DVec3> = was.iter().map(|&p| p + shift).collect();
        assert!(same(now, &want), "copy {k}");
    }
    assert_eq!(kept(&e, rep), 0, "nothing stored");
}

#[test]
fn a_turned_center_turns_each_copy_back_around_its_point() {
    let (mut e, proto, rep) = points(false, true);
    let (was, box_was) = (each_copy(&e), proto_points(&e, proto));
    turn_center(&mut e);
    let turned = DMat3::from_mat4(e.scene.world_matrix(proto).unwrap());
    assert!(turned.abs_diff_eq(DMat3::from_rotation_y(40_f64.to_radians()), 1e-9));
    assert!(same(&proto_points(&e, proto), &box_was), "the mesh stays");
    for (k, (now, was)) in each_copy(&e).iter().zip(&was).enumerate() {
        let point = DVec3::new(2. * k as f64, 0., 1.);
        let back = shape(k) * turned.transpose() * shape(k).inverse();
        let want: Vec<DVec3> = was.iter().map(|&p| point + back * (p - point)).collect();
        assert!(same(now, &want), "copy {k}");
        assert!(!same(now, was), "copy {k} turned");
    }
    assert_eq!(kept(&e, rep), 0, "nothing stored");
}

#[test]
fn only_the_center_as_it_is_now_counts() {
    let edit = |e: &mut Editor| {
        run(e, "operandi.center.toBounds side:bottom");
        turn_center(e);
    };
    let (mut after, _, _) = points(false, true);
    edit(&mut after);
    let (mut before, proto, cloud) = points(false, false);
    edit(&mut before);
    instancer(&mut before, cloud, proto, false);
    assert!(same(&shown(&after), &shown(&before)));
}

#[test]
fn moving_the_center_there_and_back_keeps_nothing() {
    let (mut e, proto, rep) = scene(false);
    e.dispatch(Command::SelectItem(Some(proto))).unwrap();
    run(&mut e, "operandi.center.toBounds side:top");
    run(&mut e, "operandi.center.toBounds side:center");
    // A 0.2 m box built around its middle: the middle is where it began.
    assert_eq!(kept(&e, rep), 0);
}

#[test]
fn save_and_reopen_keep_the_copies_in_place() {
    let (mut e, proto, rep) = scene(false);
    let plain = {
        let (mut off, _, _) = points(false, true);
        run(&mut off, "operandi.center.toBounds side:bottom");
        persistence::encode(&off.scene).unwrap()
    };
    assert!(!String::from_utf8_lossy(&plain).contains("keep_copies_in_place"));
    let feature = scene_features::version_of("replica_centers").unwrap();
    let version = |bytes: &[u8]| {
        let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        doc["version"].as_u64().unwrap() as u32
    };
    assert!(version(&plain) < feature, "off: saved as before");
    e.dispatch(Command::SelectItem(Some(proto))).unwrap();
    run(&mut e, "operandi.center.toBounds side:bottom");
    let copies = shown(&e);
    let bytes = persistence::encode(&e.scene).unwrap();
    assert!(version(&bytes) >= feature);
    let opened = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(kept(&opened, rep), 1);
    assert!(settings(&opened, rep).keep_copies_in_place);
    assert!(same(&shown(&opened), &copies));
    let r = opened
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_deref()
        .unwrap();
    assert!(!r.center_offsets[&proto].abs_diff_eq(DMat4::IDENTITY, 1e-9));
}

#[test]
fn an_instancer_from_a_preset_keeps_its_copies_in_place() {
    let (mut e, proto, _) = scene(false);
    e.dispatch(Command::SelectItem(Some(proto))).unwrap();
    run(&mut e, "operandi.center.toBounds side:bottom");
    let copies = shown(&e);
    let all = e.scene.items.iter().map(|i| i.id).collect();
    e.dispatch(Command::SelectItems(all)).unwrap();
    let built = preset::PresetSource::Items.build(&e.scene).unwrap();
    // A scene whose own items take the first ids.
    let mut other = Editor::default();
    for _ in 0..7 {
        other.dispatch(Command::NewMesh).unwrap();
    }
    other
        .dispatch(Command::LoadPreset {
            preset: Box::new(built.preset),
            group: None,
        })
        .unwrap();
    let mut loaded = other.scene.items.iter().filter(|i| i.replicator.is_some());
    let r = loaded.next().unwrap().replicator.as_deref().unwrap();
    assert_ne!(r.prototype, proto, "the mesh has a new id");
    assert_eq!(
        r.center_offsets.keys().copied().collect::<Vec<_>>(),
        [r.prototype]
    );
    assert!(same(&shown(&other), &copies), "every copy stays");
}
