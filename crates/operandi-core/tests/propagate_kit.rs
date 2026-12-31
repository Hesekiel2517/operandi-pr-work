//! The Propagate kit port (h3d_propagate_tools, MIT; DEPENDENCIES.md):
//! Propagate Item (and its group and copy forms), Propagate Children,
//! Replace with Instance, and the Center commands on instanced meshes.
//! Acceptance criteria (provisional, docs/questions/propagate-kit.md, PKT):
//!
//! 1. Propagate Item puts a Mesh Instance of the last-picked mesh at every
//!    other selected item: that item's position and rotation, the source's
//!    scale, the item's parent; the copies end up selected; one undo step.
//! 2. `group:true` gathers the copies under "<source> instances"; `mode:copy`
//!    copies the source with its children instead of instancing.
//! 3. Propagate Children copies the host's children under every target,
//!    keeping their local transforms; mesh children become instances.
//! 4. Replace with Instance swaps items for instances that take their name,
//!    parent, children and world transform; Group Locators are left alone.
//! 5. Center to Bounding Box and Center to Pivot work on a mesh that has
//!    Mesh Instances: the geometry stays where it is in the world and each
//!    instance keeps its transform, so its shape shifts by minus (its size ×
//!    its turn × the center's move) and turns the other way around its own
//!    center (CMC-02, CMC-03, CMC-05). One undo step, undone in one.
//!    With the mesh's Keep Copies in Place on, the instances' look and
//!    their children stay too. The setting saves with the scene
//!    (`instance_centers`); off, a scene saves as before.
//! 6. An instance's own center stays refused; refusals (nothing to do, bad
//!    arguments) leave the scene and the undo history alone.
use glam::{DMat3, DMat4, DVec3};
use operandi_core::item_list::AddItemKind;
use operandi_core::*;

const EPS: f64 = 1e-9;

fn mesh(e: &mut Editor, name: &str, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.selection.item.unwrap();
    let item = e.scene.item_mut(id).unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    item.transform.translation = at;
    item.name = name.into();
    id
}

fn locator(e: &mut Editor, kind: AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// Picks `ids` in that order (the last is the primary item).
fn select(e: &mut Editor, ids: &[u64]) {
    let mut order = ids.to_vec();
    order.rotate_right(1);
    e.dispatch(Command::SelectItems(order)).unwrap();
}

fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("headless")
        .map(|_| ())
}

fn world(e: &Editor, id: u64) -> DMat4 {
    e.scene.world_matrix(id).unwrap()
}

/// Where item `id` shows its mesh's points in the world.
fn world_points(e: &Editor, id: u64) -> Vec<DVec3> {
    let w = world(e, id);
    let item = e.scene.item(id).unwrap();
    item.mesh
        .vertices
        .iter()
        .map(|&p| w.transform_point3(p))
        .collect()
}

fn same_points(a: &[DVec3], b: &[DVec3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.abs_diff_eq(*q, 1e-7))
}

fn new_ids(before: &Scene, e: &Editor) -> Vec<u64> {
    e.scene
        .items
        .iter()
        .map(|i| i.id)
        .filter(|id| before.item(*id).is_none())
        .collect()
}

/// A source box scaled by 2 and two targets, one turned 90° about Y and
/// parented under a locator.
struct Fixture {
    e: Editor,
    source: u64,
    t1: u64,
    t2: u64,
    parent: u64,
}

fn fixture() -> Fixture {
    let mut e = Editor::default();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let source = mesh(&mut e, "Bolt", DVec3::ZERO);
    e.scene.item_mut(source).unwrap().transform.scale = DVec3::splat(2.0);
    let parent = locator(&mut e, AddItemKind::Locator);
    e.scene.item_mut(parent).unwrap().transform.translation = DVec3::new(0.0, 5.0, 0.0);
    let t1 = mesh(&mut e, "Spot", DVec3::new(3.0, 0.0, 0.0));
    let t2 = mesh(&mut e, "Spot", DVec3::new(0.0, 0.0, 4.0));
    e.scene.item_mut(t2).unwrap().transform.rotation =
        DVec3::new(0.0, std::f64::consts::FRAC_PI_2, 0.0);
    e.scene.set_parent(t2, Some(parent), false).unwrap();
    Fixture {
        e,
        source,
        t1,
        t2,
        parent,
    }
}

// ------------------------------------------------------- Propagate Item

#[test]
fn propagate_puts_an_instance_at_every_target() {
    let mut f = fixture();
    select(&mut f.e, &[f.t1, f.t2, f.source]);
    let before = f.e.scene.clone();
    let steps = f.e.history.undo.len();
    run(&mut f.e, "item.propagate").unwrap();
    assert_eq!(f.e.history.undo.len(), steps + 1, "one undo step");
    let made = new_ids(&before, &f.e);
    assert_eq!(made.len(), 2);
    for (&copy, target) in made.iter().zip([f.t1, f.t2]) {
        let item = f.e.scene.item(copy).unwrap();
        assert_eq!(f.e.scene.instance_source(copy), Some(f.source));
        assert_eq!(item.parent, f.e.scene.item(target).unwrap().parent);
        let (w, t) = (world(&f.e, copy), world(&f.e, target));
        assert!(w.w_axis.abs_diff_eq(t.w_axis, EPS), "target's position");
        let axes = |m: DMat4| m.x_axis.truncate().normalize();
        assert!(axes(w).abs_diff_eq(axes(t), EPS), "target's rotation");
        assert!(
            (w.x_axis.truncate().length() - 2.0).abs() < EPS,
            "own scale"
        );
        let at = f.e.scene.item_index(target).unwrap();
        assert_eq!(
            f.e.scene.item_index(copy),
            Some(at + 1),
            "right after the target"
        );
    }
    let mut picked = f.e.scene.selected_items();
    picked.sort_unstable();
    assert_eq!(picked, made, "the copies are selected");
    f.e.dispatch(Command::Undo).unwrap();
    assert!(new_ids(&before, &f.e).is_empty());
}

#[test]
fn propagate_then_group_gathers_the_copies() {
    let mut f = fixture();
    select(&mut f.e, &[f.t1, f.t2, f.source]);
    let before = f.e.scene.clone();
    run(&mut f.e, "item.propagate group:true").unwrap();
    let group = f.e.scene.selection.item.unwrap();
    let g = f.e.scene.item(group).unwrap();
    assert!(g.is_group_locator());
    assert_eq!(g.name, "Bolt instances");
    let copies: Vec<u64> = new_ids(&before, &f.e)
        .into_iter()
        .filter(|&id| id != group)
        .collect();
    assert_eq!(copies.len(), 2);
    for (&copy, target) in copies.iter().zip([f.t1, f.t2]) {
        assert_eq!(f.e.scene.item(copy).unwrap().parent, Some(group));
        assert!(
            world(&f.e, copy)
                .w_axis
                .abs_diff_eq(world(&f.e, target).w_axis, EPS)
        );
    }
}

#[test]
fn propagate_copy_brings_the_children() {
    let mut f = fixture();
    let child = mesh(&mut f.e, "Nut", DVec3::new(0.0, 1.0, 0.0));
    f.e.scene.set_parent(child, Some(f.source), false).unwrap();
    select(&mut f.e, &[f.t1, f.source]);
    let before = f.e.scene.clone();
    run(&mut f.e, "item.propagate mode:copy").unwrap();
    let made = new_ids(&before, &f.e);
    assert_eq!(made.len(), 2, "the copy and its child");
    let root = f.e.scene.selection.item.unwrap();
    assert_eq!(
        f.e.scene.item(root).unwrap().instance_of,
        None,
        "a real copy"
    );
    let copied = made.iter().find(|&&id| id != root).unwrap();
    assert_eq!(f.e.scene.item(*copied).unwrap().parent, Some(root));
}

#[test]
fn propagate_needs_a_target() {
    let mut f = fixture();
    select(&mut f.e, &[f.source]);
    let steps = f.e.history.undo.len();
    let items = f.e.scene.items.len();
    assert!(run(&mut f.e, "item.propagate").is_err());
    assert!(run(&mut f.e, "item.propagate mode:sideways").is_err());
    assert_eq!(
        (f.e.history.undo.len(), f.e.scene.items.len()),
        (steps, items)
    );
}

// --------------------------------------------------- Propagate Children

#[test]
fn propagate_children_copies_the_parts_under_every_target() {
    let mut f = fixture();
    let host = locator(&mut f.e, AddItemKind::Locator);
    let part = mesh(&mut f.e, "Leg", DVec3::new(0.5, -1.0, 0.0));
    f.e.scene.set_parent(part, Some(host), false).unwrap();
    let local = f.e.scene.item(part).unwrap().transform.clone();
    select(&mut f.e, &[f.t1, f.t2, host]);
    run(&mut f.e, "item.propagateChildren").unwrap();
    for target in [f.t1, f.t2] {
        let under: Vec<_> =
            f.e.scene
                .items
                .iter()
                .filter(|i| i.parent == Some(target))
                .collect();
        assert_eq!(under.len(), 1);
        assert_eq!(under[0].transform, local, "same local transform");
        assert_eq!(f.e.scene.instance_source(under[0].id), Some(part));
    }
}

#[test]
fn propagate_children_needs_children() {
    let mut f = fixture();
    select(&mut f.e, &[f.t1, f.source]);
    let steps = f.e.history.undo.len();
    assert!(run(&mut f.e, "item.propagateChildren").is_err());
    assert_eq!(f.e.history.undo.len(), steps);
}

// ------------------------------------------------ Replace with Instance

#[test]
fn replace_takes_name_parent_children_and_transform() {
    let mut f = fixture();
    f.e.scene.item_mut(f.t2).unwrap().transform.scale = DVec3::new(1.0, 3.0, 1.0);
    let child = mesh(&mut f.e, "Cap", DVec3::new(0.0, 2.0, 0.0));
    f.e.scene.set_parent(child, Some(f.t2), true).unwrap();
    let child_world = world(&f.e, child);
    let target_world = world(&f.e, f.t2);
    let at = f.e.scene.item_index(f.t2).unwrap();
    select(&mut f.e, &[f.t2, f.source]);
    run(&mut f.e, "item.replaceWithInstance").unwrap();
    assert!(f.e.scene.item(f.t2).is_none(), "the item is gone");
    let new = f.e.scene.selection.item.unwrap();
    let item = f.e.scene.item(new).unwrap();
    assert_eq!(item.name, "Spot");
    assert_eq!(item.parent, Some(f.parent));
    assert_eq!(f.e.scene.instance_source(new), Some(f.source));
    assert_eq!(
        f.e.scene.item_index(new),
        Some(at),
        "same place in the list"
    );
    assert!(world(&f.e, new).abs_diff_eq(target_world, 1e-9));
    assert_eq!(f.e.scene.item(child).unwrap().parent, Some(new));
    assert!(world(&f.e, child).abs_diff_eq(child_world, 1e-9));
}

#[test]
fn replace_leaves_group_locators_alone() {
    let mut f = fixture();
    let group = locator(&mut f.e, AddItemKind::GroupLocator);
    select(&mut f.e, &[group, f.source]);
    assert!(run(&mut f.e, "item.replaceWithInstance").is_err());
    select(&mut f.e, &[group, f.t1, f.source]);
    run(&mut f.e, "item.replaceWithInstance").unwrap();
    assert!(f.e.scene.item(group).is_some());
    assert!(f.e.scene.item(f.t1).is_none());
}

// ------------------------------- Center commands on instanced meshes

/// The fixture's source, moved and turned, with an instance elsewhere.
fn instanced() -> (Fixture, u64) {
    let mut f = fixture();
    let s = f.e.scene.item_mut(f.source).unwrap();
    s.transform.translation = DVec3::new(1.0, 2.0, 3.0);
    s.transform.rotation = DVec3::new(0.3, 0.2, 0.1);
    f.e.dispatch(Command::NewMesh).unwrap();
    let inst = f.e.scene.selection.item.unwrap();
    let item = f.e.scene.item_mut(inst).unwrap();
    item.instance_of = Some(f.source);
    item.transform.translation = DVec3::new(-4.0, 0.0, 1.0);
    item.transform.rotation = DVec3::new(0.0, 1.0, 0.0);
    f.e.scene.sync_instances(None);
    (f, inst)
}

/// Turns the source's Keep Copies in Place on, as a script does.
fn keep_copies(f: &mut Fixture) {
    let line = format!("item.channel keepCopiesInPlace true item:{}", f.source);
    run(&mut f.e, &line).unwrap();
    let source = f.e.scene.item(f.source).unwrap();
    assert!(source.common.keep_copies_in_place);
}

/// The source at (1, 2, 3), unturned and unscaled, with a scaled and a turned and scaled
/// instance, each with a child.
fn measured() -> (Fixture, [u64; 2], [u64; 2]) {
    let (mut f, turned) = instanced();
    let t = &mut f.e.scene.item_mut(f.source).unwrap().transform;
    (t.rotation, t.scale) = (DVec3::ZERO, DVec3::ONE);
    f.e.dispatch(Command::NewMesh).unwrap();
    let scaled = f.e.scene.selection.item.unwrap();
    f.e.scene.item_mut(scaled).unwrap().instance_of = Some(f.source);
    for id in [scaled, turned] {
        let t = &mut f.e.scene.item_mut(id).unwrap().transform;
        t.scale = DVec3::splat(1.612);
    }
    f.e.scene.sync_instances(None);
    let children = [scaled, turned].map(|id| {
        let child = locator(&mut f.e, AddItemKind::Locator);
        f.e.scene.set_parent(child, Some(id), false).unwrap();
        child
    });
    let source = f.source;
    select(&mut f.e, &[source]);
    (f, [scaled, turned], children)
}

#[test]
fn a_moved_center_shifts_each_instance_against_the_move() {
    let (mut f, instances, children) = measured();
    let steps = f.e.history.undo.len();
    let placed = instances.map(|id| world(&f.e, id));
    let kids = children.map(|id| world(&f.e, id));
    let was = instances.map(|id| world_points(&f.e, id));
    let mesh_was = world_points(&f.e, f.source);
    let center_was = world(&f.e, f.source).w_axis;
    run(&mut f.e, "operandi.center.toBounds side:top").unwrap();
    assert_eq!(f.e.history.undo.len(), steps + 1, "one undo step");
    let moved = (world(&f.e, f.source).w_axis - center_was).truncate();
    assert!(moved.length() > 0.1, "the center moved");
    assert!(same_points(&world_points(&f.e, f.source), &mesh_was));
    for k in 0..2 {
        assert!(world(&f.e, instances[k]).abs_diff_eq(placed[k], EPS));
        assert!(world(&f.e, children[k]).abs_diff_eq(kids[k], EPS));
        let shift = -(DMat3::from_mat4(placed[k]) * moved);
        let want: Vec<DVec3> = was[k].iter().map(|&p| p + shift).collect();
        assert!(same_points(&world_points(&f.e, instances[k]), &want), "{k}");
    }
    f.e.dispatch(Command::Undo).unwrap();
    for k in 0..2 {
        assert!(same_points(&world_points(&f.e, instances[k]), &was[k]));
    }
}

#[test]
fn a_turned_center_turns_each_instance_back_around_its_own_center() {
    let (mut f, instances, _) = measured();
    let placed = instances.map(|id| world(&f.e, id));
    let was = instances.map(|id| world_points(&f.e, id));
    let mesh_was = world_points(&f.e, f.source);
    f.e.dispatch(Command::Mode(Mode::Center)).unwrap();
    f.e.dispatch(Command::Activate(Tool::Rotate)).unwrap();
    let mut params = f.e.session.live.as_ref().unwrap().params.clone();
    params.delta = DVec3::Y * 40.0;
    f.e.dispatch(Command::Preview(params)).unwrap();
    // The view shows the instances turning, as they end up.
    let shown = f.e.evaluated_display();
    let preview = shown.as_ref().unwrap_or(&f.e.scene).clone();
    f.e.dispatch(Command::Drop).unwrap();
    let turned = DMat3::from_mat4(world(&f.e, f.source));
    assert!(turned.abs_diff_eq(DMat3::from_rotation_y(40_f64.to_radians()), EPS));
    assert!(same_points(&world_points(&f.e, f.source), &mesh_was));
    for k in 0..2 {
        let (shape, center) = (DMat3::from_mat4(placed[k]), placed[k].w_axis.truncate());
        let back = shape * turned.transpose() * shape.inverse();
        let want: Vec<DVec3> = was[k]
            .iter()
            .map(|&p| center + back * (p - center))
            .collect();
        let now = world_points(&f.e, instances[k]);
        assert!(same_points(&now, &want), "{k}");
        assert!(!same_points(&now, &was[k]), "{k} turned");
        let item = preview.item(instances[k]).unwrap();
        let w = preview.world_matrix(instances[k]).unwrap();
        let live: Vec<DVec3> = item
            .mesh
            .vertices
            .iter()
            .map(|&p| w.transform_point3(p))
            .collect();
        assert!(same_points(&live, &want), "{k} in the preview");
    }
}

#[test]
fn keep_copies_in_place_saves_and_is_for_the_source_only() {
    let (mut f, inst) = instanced();
    let plain = persistence::encode(&f.e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("keep_copies_in_place"));
    let steps = f.e.history.undo.len();
    let line = format!("item.channel keepCopiesInPlace true item:{inst}");
    assert!(run(&mut f.e, &line).is_err(), "an instance has no such row");
    assert_eq!(f.e.history.undo.len(), steps);
    keep_copies(&mut f);
    assert_eq!(f.e.history.undo.len(), steps + 1, "one undo step");
    let bytes = persistence::encode(&f.e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let feature = scene_features::version_of("instance_centers").unwrap();
    assert!(doc["version"].as_u64().unwrap() >= u64::from(feature));
    let opened = persistence::decode(&bytes).unwrap();
    assert!(opened.item(f.source).unwrap().common.keep_copies_in_place);
}

#[test]
fn center_to_bounds_moves_a_source_and_keeps_its_instances() {
    let (mut f, inst) = instanced();
    keep_copies(&mut f);
    let child = locator(&mut f.e, AddItemKind::Locator);
    f.e.scene.set_parent(child, Some(inst), false).unwrap();
    let child_was = world(&f.e, child);
    let (mesh_was, inst_was) = (world_points(&f.e, f.source), world_points(&f.e, inst));
    let center_was = world(&f.e, f.source).w_axis;
    select(&mut f.e, &[f.source]);
    let steps = f.e.history.undo.len();
    run(&mut f.e, "operandi.center.toBounds side:top").unwrap();
    assert_eq!(f.e.history.undo.len(), steps + 1, "one undo step");
    assert!(!world(&f.e, f.source).w_axis.abs_diff_eq(center_was, 1e-6));
    assert!(same_points(&world_points(&f.e, f.source), &mesh_was));
    assert!(
        same_points(&world_points(&f.e, inst), &inst_was),
        "the instance shows the points where they were"
    );
    assert!(
        world(&f.e, child).abs_diff_eq(child_was, 1e-9),
        "its child stays"
    );
    f.e.dispatch(Command::Undo).unwrap();
    assert!(world(&f.e, f.source).w_axis.abs_diff_eq(center_was, 1e-9));
    assert!(same_points(&world_points(&f.e, inst), &inst_was));
}

#[test]
fn center_to_pivot_keeps_the_instances_of_a_source() {
    let (mut f, inst) = instanced();
    keep_copies(&mut f);
    select(&mut f.e, &[f.source]);
    run(&mut f.e, "operandi.pivot.toBounds side:bottom").unwrap();
    let inst_was = world_points(&f.e, inst);
    run(&mut f.e, "operandi.center.toPivot").unwrap();
    assert!(same_points(&world_points(&f.e, inst), &inst_was));
}

#[test]
fn an_instance_itself_still_refuses_a_center_edit() {
    let (mut f, inst) = instanced();
    select(&mut f.e, &[inst]);
    let before = f.e.scene.clone();
    let steps = f.e.history.undo.len();
    assert!(run(&mut f.e, "operandi.center.toBounds side:top").is_err());
    assert_eq!(f.e.history.undo.len(), steps);
    assert!(world(&f.e, inst).abs_diff_eq(before.world_matrix(inst).unwrap(), 0.0));
}
