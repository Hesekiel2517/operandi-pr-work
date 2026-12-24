//! The point stream (Particles & Replicator concept steps 1 to 3,
//! provisional): named attributes, the Instance Set, the Array Generator,
//! Freeze Points, Point Transform / Point Shade and the Operators stack.
//! Acceptance criteria:
//!
//! 1. A cloud's own vertex maps come into the stream as attributes; a
//!    `visible` value under 0.5 drops the copy; the Instance Set carries
//!    each copy's `color`. A scene without them makes the same copies as
//!    before.
//! 2. Array Generator: Grid, Circle and Line lay out the expected points in
//!    the generator's own space; its transform moves them; Random Ids are
//!    unique; Max Points cuts the list.
//! 3. Point Transform moves, turns and scales points by Strength × falloff;
//!    off, points pass through. Point Shade writes `color`.
//! 4. Operators stack: Add puts an operator between an Instancer and its
//!    source; Move swaps neighbours; Remove reconnects; each is one undo
//!    step.
//! 5. Freeze Points makes a hidden points mesh with the attributes as
//!    maps; the copies stay where they were.
//! 6. Settings save (at the point_stream feature's version) and reopen;
//!    bad settings are refused.
use glam::{DMat4, DVec3};
use operandi_core::duplication::array_generator::{ArrayLayout, ArrayShape};
use operandi_core::duplication::generator::{Generator, GeneratorKind};
use operandi_core::duplication::instance_set::instance_set;
use operandi_core::duplication::point_op::{self, OpKind, PointOp, ShadeBy, ShadeOp, TransformOp};
use operandi_core::duplication::point_set::{self, attr};
use operandi_core::replicator::{self, Replicator};
use operandi_core::*;
use std::collections::BTreeMap;

fn add(e: &mut Editor, kind: item_list::AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

/// A 0.2 m box prototype.
fn proto(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    id
}

fn set_generator(e: &mut Editor, id: u64, f: impl FnOnce(&mut Generator)) -> Result<()> {
    let mut g = e
        .scene
        .item(id)
        .unwrap()
        .generator
        .as_deref()
        .unwrap()
        .clone();
    f(&mut g);
    e.dispatch(Command::SetGenerator {
        item: id,
        settings: Box::new(g),
    })
}

fn set_op(e: &mut Editor, id: u64, f: impl FnOnce(&mut PointOp)) -> Result<()> {
    let mut o = e
        .scene
        .item(id)
        .unwrap()
        .point_op
        .as_deref()
        .unwrap()
        .clone();
    f(&mut o);
    e.dispatch(Command::SetPointOp {
        item: id,
        settings: Box::new(o),
    })
}

fn instancer(e: &mut Editor, source: u64, proto: u64) -> u64 {
    let rep = add(e, item_list::AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: source,
            prototype: proto,
            ..Default::default()
        }),
    })
    .unwrap();
    rep
}

/// A Grid Array Generator (3 × 1 × 2 over 2 × 0 × 1 m, from the origin)
/// read by an Instancer of a box.
fn grid_scene() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let p = proto(&mut e);
    let g = add(&mut e, item_list::AddItemKind::ArrayGenerator);
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.count = [3, 1, 2];
        a.size = DVec3::new(2., 0., 1.);
        a.centered = false;
    })
    .unwrap();
    let rep = instancer(&mut e, g, p);
    e.history.undo.clear();
    (e, p, g, rep)
}

fn positions(e: &Editor, id: u64) -> BTreeMap<u64, DVec3> {
    let set = point_set::of_item(&e.scene, id, usize::MAX).unwrap();
    set.ids
        .iter()
        .zip(&set.positions)
        .map(|(i, p)| (*i, set.world.transform_point3(*p)))
        .collect()
}

fn close(a: DVec3, b: DVec3) -> bool {
    (a - b).length() < 1e-9
}

#[test]
fn grid_circle_and_line_lay_out_points_in_the_generators_space() {
    let (mut e, _, g, rep) = grid_scene();
    let at = positions(&e, g);
    assert_eq!(at.len(), 6);
    assert!(close(at[&0], DVec3::ZERO));
    assert!(close(at[&2], DVec3::new(2., 0., 0.)));
    assert!(close(at[&5], DVec3::new(2., 0., 1.)));
    assert_eq!(replicator::copies(&e.scene, rep, false).len(), 6);
    // The generator's own transform moves its points.
    e.scene.item_mut(g).unwrap().transform.translation = DVec3::new(0., 3., 0.);
    assert!(close(positions(&e, g)[&0], DVec3::new(0., 3., 0.)));
    e.scene.item_mut(g).unwrap().transform.translation = DVec3::ZERO;
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.shape = ArrayShape::Circle;
        a.count[0] = 4;
        a.radius = 1.;
    })
    .unwrap();
    let at = positions(&e, g);
    assert_eq!(at.len(), 4, "a full turn doesn't repeat its start");
    assert!(close(at[&0], DVec3::X));
    assert!(close(at[&1], DVec3::new(0., 0., -1.)));
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.shape = ArrayShape::Line;
        a.count[0] = 3;
        a.size = DVec3::new(0., 4., 0.);
        a.step_scale = 50.;
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    assert!(close(set.positions[2], DVec3::new(0., 4., 0.)));
    assert!(close(set.scales[2], DVec3::splat(0.25)));
}

#[test]
fn random_ids_are_unique_and_max_points_cuts_the_list() {
    let (mut e, _, g, _) = grid_scene();
    set_generator(&mut e, g, |g| {
        let a = g.array.as_mut().unwrap();
        a.count = [10, 10, 10];
        a.random_ids = true;
        g.max_points = 0;
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, g, usize::MAX).unwrap();
    let unique: std::collections::BTreeSet<u64> = set.ids.iter().copied().collect();
    assert_eq!(unique.len(), 1000);
    set_generator(&mut e, g, |g| g.max_points = 100).unwrap();
    assert_eq!(
        point_set::of_item(&e.scene, g, usize::MAX).unwrap().len(),
        100
    );
    // An Array Generator takes no source; zero counts are refused.
    assert!(set_generator(&mut e, g, |g| g.source = g.source.max(1)).is_err());
    assert!(set_generator(&mut e, g, |g| g.array.as_mut().unwrap().count[0] = 0).is_err());
}

#[test]
fn cloud_maps_become_attributes_visible_drops_copies_and_color_reaches_the_set() {
    let mut e = Editor::default();
    let p = proto(&mut e);
    e.dispatch(Command::NewMesh).unwrap();
    let cloud = e.scene.active().unwrap().id;
    let mut mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::new(2., 0., 0.)],
        ..Default::default()
    };
    let map = |dimension: u8, values: Vec<Vec<f64>>| TypedMap {
        kind: if dimension == 1 { "weight1" } else { "vector3" }.into(),
        dimension,
        zero_default: false,
        points: values
            .into_iter()
            .enumerate()
            .map(|(v, x)| (v as u32, x))
            .collect(),
        corners: Vec::new(),
    };
    mesh.attributes.typed_maps.insert(
        attr::VISIBLE.into(),
        map(1, vec![vec![1.], vec![0.], vec![1.]]),
    );
    mesh.attributes.typed_maps.insert(
        attr::COLOR.into(),
        map(
            3,
            vec![vec![1., 0., 0.], vec![0., 1., 0.], vec![0., 0., 1.]],
        ),
    );
    e.scene.item_mut(cloud).unwrap().mesh = mesh.into();
    let rep = instancer(&mut e, cloud, p);
    let set = point_set::of_item(&e.scene, cloud, usize::MAX).unwrap();
    assert_eq!(set.number(attr::VISIBLE, 1), Some(0.));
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
fn point_transform_follows_strength_and_enable_and_shade_writes_color() {
    let (mut e, _, g, rep) = grid_scene();
    let before = positions(&e, g);
    let op = e
        .dispatch(Command::AddInstancerOperator {
            item: rep,
            kind: Box::new(OpKind::Transform(TransformOp::default())),
        })
        .map(|_| point_op::operator_chain(&e.scene, rep).0[0])
        .unwrap();
    set_op(&mut e, op, |o| {
        o.strength = 50.;
        if let OpKind::Transform(t) = &mut o.kind {
            t.position = DVec3::new(0., 2., 0.);
            t.scale = DVec3::splat(300.);
        }
    })
    .unwrap();
    let after = positions(&e, op);
    for (id, p) in &before {
        assert!(close(after[id], *p + DVec3::new(0., 1., 0.)));
    }
    let set = point_set::of_item(&e.scene, op, usize::MAX).unwrap();
    assert!(
        close(set.scales[0], DVec3::splat(2.)),
        "halfway from 100 % to 300 %"
    );
    // Copies follow the operator.
    let copy = replicator::copies(&e.scene, rep, false)[0];
    assert!(close(
        copy.world.w_axis.truncate(),
        before[&copy.id] + DVec3::Y
    ));
    set_op(&mut e, op, |o| o.enabled = false).unwrap();
    assert_eq!(positions(&e, op), before);
    // A Point Shade by random writes a colour between its two ends.
    let shade = add(&mut e, item_list::AddItemKind::PointShade);
    set_op(&mut e, shade, |o| {
        o.input = op;
        o.kind = OpKind::Shade(ShadeOp {
            by: ShadeBy::Random,
            start: DVec3::ZERO,
            end: DVec3::ONE,
            ..Default::default()
        });
    })
    .unwrap();
    let set = point_set::of_item(&e.scene, shade, usize::MAX).unwrap();
    let c = set.vector(attr::COLOR, 0).unwrap();
    assert!(c.x == c.y && c.y == c.z && (0.0..=1.).contains(&c.x));
    // The kind can't change.
    assert!(
        set_op(&mut e, shade, |o| o.kind =
            OpKind::Transform(TransformOp::default()))
        .is_err()
    );
}

#[test]
fn a_falloff_shapes_a_point_transform() {
    let (mut e, _, g, _) = grid_scene();
    let falloff = e
        .scene
        .add_falloff_item(
            None,
            ShapeWeights::new(
                Falloff::Linear(LinearFalloff {
                    start: DVec3::new(0., 0., 0.),
                    end: DVec3::new(2., 0., 0.),
                    ..Default::default()
                }),
                Vec::new(),
            )
            .unwrap(),
        )
        .unwrap();
    let op = add(&mut e, item_list::AddItemKind::PointTransform);
    set_op(&mut e, op, |o| {
        o.input = g;
        o.falloff = falloff;
        if let OpKind::Transform(t) = &mut o.kind {
            t.position = DVec3::Y;
        }
    })
    .unwrap();
    let before = positions(&e, g);
    let after = positions(&e, op);
    let lift = |id: u64| after[&id].y - before[&id].y;
    // Along the falloff the lift changes, and it never passes the full move.
    assert!((lift(0) - lift(2)).abs() > 0.5);
    assert!(
        before
            .keys()
            .all(|id| (0.0..=1.0 + 1e-9).contains(&lift(*id)))
    );
    // A falloff link to something that isn't a falloff is refused.
    assert!(set_op(&mut e, op, |o| o.falloff = g).is_err());
}

#[test]
fn the_operators_stack_adds_moves_and_removes_in_one_step_each() {
    let (mut e, _, g, rep) = grid_scene();
    let chain = |e: &Editor| point_op::operator_chain(&e.scene, rep);
    let add_op = |e: &mut Editor, kind: OpKind| {
        e.dispatch(Command::AddInstancerOperator {
            item: rep,
            kind: Box::new(kind),
        })
        .unwrap();
        chain(e).0[0]
    };
    let a = add_op(&mut e, OpKind::Transform(TransformOp::default()));
    let b = add_op(&mut e, OpKind::Shade(ShadeOp::default()));
    assert_eq!(chain(&e), (vec![b, a], Some(g)));
    assert_eq!(e.history.undo.len(), 2);
    e.dispatch(Command::MovePointOp {
        instancer: rep,
        item: a,
        to: point_op::StackMove::Up,
    })
    .unwrap();
    assert_eq!(chain(&e), (vec![a, b], Some(g)));
    e.dispatch(Command::RemovePointOp { item: a }).unwrap();
    assert_eq!(chain(&e), (vec![b], Some(g)));
    assert!(e.scene.item(a).is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(chain(&e), (vec![a, b], Some(g)));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(chain(&e), (vec![b, a], Some(g)));
}

#[test]
fn freeze_points_keeps_the_copies_and_writes_attributes_as_maps() {
    let (mut e, _, g, rep) = grid_scene();
    let shade = e
        .dispatch(Command::AddInstancerOperator {
            item: rep,
            kind: Box::new(OpKind::Shade(ShadeOp::default())),
        })
        .map(|_| point_op::operator_chain(&e.scene, rep).0[0])
        .unwrap();
    let before: Vec<DMat4> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.world)
        .collect();
    e.dispatch(Command::FreezePoints { item: shade }).unwrap();
    let frozen = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_ref()
        .unwrap()
        .point_source;
    assert_ne!(frozen, shade);
    let item = e.scene.item(frozen).unwrap();
    assert!(item.is_mesh() && !item.visible);
    assert!(item.mesh.attributes.typed_maps.contains_key(attr::COLOR));
    let after: Vec<DMat4> = replicator::copies(&e.scene, rep, false)
        .iter()
        .map(|c| c.world)
        .collect();
    assert_eq!(before.len(), after.len());
    assert!(
        before
            .iter()
            .zip(&after)
            .all(|(a, b)| a.abs_diff_eq(*b, 1e-9))
    );
    // The generator and the operator stay.
    assert!(e.scene.item(g).is_some() && e.scene.item(shade).is_some());
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(frozen).is_none());
}

#[test]
fn settings_save_at_the_point_stream_version_and_reopen() {
    let (mut e, _, g, rep) = grid_scene();
    e.dispatch(Command::AddInstancerOperator {
        item: rep,
        kind: Box::new(OpKind::Transform(TransformOp::default())),
    })
    .unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        doc["version"],
        operandi_core::scene_features::version_of("point_stream").unwrap()
    );
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back, e.scene);
    let kind = back.item(g).unwrap().generator.as_ref().unwrap().kind;
    assert_eq!(kind, GeneratorKind::Array);
    assert_eq!(
        back.item(g).unwrap().generator.as_ref().unwrap().array,
        e.scene.item(g).unwrap().generator.as_ref().unwrap().array
    );
    // Bad settings are refused.
    let op = point_op::operator_chain(&e.scene, rep).0[0];
    assert!(set_op(&mut e, op, |o| o.strength = f64::NAN).is_err());
    assert!(set_op(&mut e, op, |o| o.input = op).is_err());
    assert!(
        ArrayLayout {
            step_scale: 0.,
            ..Default::default()
        }
        .validate()
        .is_err()
    );
}
