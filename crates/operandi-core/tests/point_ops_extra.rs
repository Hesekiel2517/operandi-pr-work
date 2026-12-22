//! Test-build point operators (Particles & Replicator concept steps 5 and
//! 6, provisional): Point Attribute, Variant, Time, Filter, Align and
//! Expression. Acceptance criteria:
//!
//! 1. Attribute sets, adds, multiplies and randomizes a named number,
//!    blended by Strength.
//! 2. Variant writes `variant`; added from an Instancer's stack it turns
//!    the Instancer's pick to Point Map, so copies use those variants.
//! 3. Time writes `time_offset` and `time_scale`, which reach the Instance
//!    Set.
//! 4. Filter hides points (Falloff threshold, Random share, Attribute
//!    range, Invert); hidden points make no copies.
//! 5. Align aims the chosen axis at an item, a direction or outward.
//! 6. Expression writes an attribute or the position from the simulation
//!    rule language; a bad expression is reported and changes nothing.
use glam::DVec3;
use operandi_core::duplication::instance_set::instance_set;
use operandi_core::duplication::point_op::{self, OpKind, PointOp};
use operandi_core::duplication::point_op_extra::*;
use operandi_core::duplication::point_set::{self, PointSet, attr};
use operandi_core::replicator::{self, Replicator, Variant, VariantPick};
use operandi_core::*;

fn add(e: &mut Editor, kind: item_list::AddItemKind) -> u64 {
    e.dispatch(Command::AddItem(kind)).unwrap();
    e.scene.selection.item.unwrap()
}

fn proto(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.2), 0)
        .unwrap()
        .into();
    id
}

/// A 3 × 1 × 2 grid (x 0, 1, 2; z 0, 1) read by an Instancer of a box.
fn scene() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let p = proto(&mut e);
    let g = add(&mut e, item_list::AddItemKind::ArrayGenerator);
    let mut gen_ = e
        .scene
        .item(g)
        .unwrap()
        .generator
        .as_deref()
        .unwrap()
        .clone();
    let a = gen_.array.as_mut().unwrap();
    a.count = [3, 1, 2];
    a.size = DVec3::new(2., 0., 1.);
    a.centered = false;
    e.dispatch(Command::SetGenerator {
        item: g,
        settings: Box::new(gen_),
    })
    .unwrap();
    let rep = add(&mut e, item_list::AddItemKind::Replicator);
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(Replicator {
            point_source: g,
            prototype: p,
            ..Default::default()
        }),
    })
    .unwrap();
    (e, p, g, rep)
}

/// Adds a `word` operator to the Instancer, sets it with `f`, and returns
/// its id.
fn op(e: &mut Editor, rep: u64, word: &str, f: impl FnOnce(&mut PointOp)) -> Result<u64> {
    e.dispatch(Command::AddInstancerOperator {
        item: rep,
        kind: Box::new(OpKind::parse(word).unwrap()),
    })?;
    let id = point_op::operator_chain(&e.scene, rep).0[0];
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
    })?;
    Ok(id)
}

fn points(e: &Editor, id: u64) -> PointSet {
    point_set::of_item(&e.scene, id, usize::MAX).unwrap()
}

fn numbers(set: &PointSet, name: &str) -> Vec<Option<f64>> {
    (0..set.len()).map(|i| set.number(name, i)).collect()
}

#[test]
fn every_kind_parses_and_names_itself() {
    for w in OpKind::WORDS {
        let k = OpKind::parse(w).unwrap();
        assert!(k.name().starts_with("Point "), "{w}");
        assert!(PointOp::of(k).validate().is_ok(), "{w}");
    }
}

#[test]
fn attribute_sets_adds_multiplies_and_randomizes() {
    let (mut e, _, _, rep) = scene();
    let a = op(&mut e, rep, "attribute", |o| {
        o.kind = OpKind::Attribute(AttributeOp {
            name: "heat".into(),
            value: 4.,
            ..Default::default()
        });
        o.strength = 50.;
    })
    .unwrap();
    assert!(
        numbers(&points(&e, a), "heat")
            .iter()
            .all(|v| *v == Some(2.))
    );
    let b = op(&mut e, rep, "attribute", |o| {
        o.kind = OpKind::Attribute(AttributeOp {
            name: "heat".into(),
            mode: AttributeMode::Multiply,
            value: 3.,
            ..Default::default()
        });
    })
    .unwrap();
    assert!(
        numbers(&points(&e, b), "heat")
            .iter()
            .all(|v| *v == Some(6.))
    );
    let c = op(&mut e, rep, "attribute", |o| {
        o.kind = OpKind::Attribute(AttributeOp {
            name: "heat".into(),
            mode: AttributeMode::Random,
            low: 10.,
            high: 20.,
            ..Default::default()
        });
    })
    .unwrap();
    let v = numbers(&points(&e, c), "heat");
    assert!(
        v.iter()
            .all(|x| x.is_some_and(|x| (10. ..=20.).contains(&x)))
    );
    assert!(
        v.windows(2).any(|w| w[0] != w[1]),
        "random differs per point"
    );
    let bad = op(&mut e, rep, "attribute", |o| {
        o.kind = OpKind::Attribute(AttributeOp {
            name: " ".into(),
            ..Default::default()
        });
    });
    assert!(bad.is_err());
}

#[test]
fn variant_sets_point_map_and_picks_in_turn() {
    let (mut e, p, _, rep) = scene();
    let q = proto(&mut e);
    let mut r = e
        .scene
        .item(rep)
        .unwrap()
        .replicator
        .as_deref()
        .unwrap()
        .clone();
    r.variants = vec![
        Variant {
            item: p,
            ..Default::default()
        },
        Variant {
            item: q,
            ..Default::default()
        },
    ];
    e.dispatch(Command::SetReplicator {
        item: rep,
        settings: Box::new(r),
    })
    .unwrap();
    let v = op(&mut e, rep, "variant", |o| {
        o.kind = OpKind::Variant(VariantOp {
            by: VariantBy::Sequence,
            count: 2,
            ..Default::default()
        });
    })
    .unwrap();
    let r = e.scene.item(rep).unwrap().replicator.as_deref().unwrap();
    assert_eq!(r.pick, VariantPick::PointMap);
    let set = points(&e, v);
    for (i, id) in set.ids.iter().enumerate() {
        assert_eq!(set.number(attr::VARIANT, i), Some((id % 2) as f64));
    }
    let copies = replicator::copies(&e.scene, rep, false);
    let firsts = copies.iter().filter(|c| c.source == p).count();
    assert_eq!((firsts, copies.len() - firsts), (3, 3));
}

#[test]
fn time_reaches_the_instance_set() {
    let (mut e, _, _, rep) = scene();
    op(&mut e, rep, "time", |o| {
        o.kind = OpKind::Time(TimeOp {
            offset: 2.,
            random_offset: 0.,
            speed: 50.,
            random_speed: 0.,
        });
    })
    .unwrap();
    let set = instance_set(&e.scene, rep, false);
    assert_eq!(set.len(), 6);
    for x in &set.extras {
        assert_eq!((x.time_offset, x.time_scale), (2., 0.5));
    }
}

#[test]
fn filter_hides_points_and_their_copies() {
    let (mut e, _, _, rep) = scene();
    let f = op(&mut e, rep, "filter", |o| {
        o.kind = OpKind::Filter(FilterOp {
            by: FilterBy::Random,
            keep: 0.,
            ..Default::default()
        });
    })
    .unwrap();
    assert!(
        numbers(&points(&e, f), attr::VISIBLE)
            .iter()
            .all(|v| *v == Some(0.))
    );
    assert!(replicator::copies(&e.scene, rep, false).is_empty());
    let mut o = e
        .scene
        .item(f)
        .unwrap()
        .point_op
        .as_deref()
        .unwrap()
        .clone();
    if let OpKind::Filter(x) = &mut o.kind {
        x.invert = true;
    }
    e.dispatch(Command::SetPointOp {
        item: f,
        settings: Box::new(o.clone()),
    })
    .unwrap();
    assert_eq!(replicator::copies(&e.scene, rep, false).len(), 6);
    // Attribute: keep x (the "x" attribute an Expression writes) in 0.5..=1.5.
    let (mut e, _, _, rep) = scene();
    op(&mut e, rep, "expression", |o| {
        o.kind = OpKind::Expression(ExpressionOp {
            attribute: "px".into(),
            text: "@x".into(),
        });
    })
    .unwrap();
    op(&mut e, rep, "filter", |o| {
        o.kind = OpKind::Filter(FilterOp {
            by: FilterBy::Attribute,
            attribute: "px".into(),
            low: 0.5,
            high: 1.5,
            ..Default::default()
        });
    })
    .unwrap();
    let copies = replicator::copies(&e.scene, rep, false);
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().all(|c| (c.world.w_axis.x - 1.).abs() < 1e-9));
}

#[test]
fn align_aims_the_axis() {
    let (mut e, _, _, rep) = scene();
    let a = op(&mut e, rep, "align", |o| {
        o.kind = OpKind::Align(AlignOp {
            to: AlignTo::Direction,
            direction: DVec3::X,
            axis: 2,
            ..Default::default()
        });
    })
    .unwrap();
    let set = points(&e, a);
    for q in &set.orientations {
        assert!((*q * DVec3::Z - DVec3::X).length() < 1e-9);
    }
    let target = add(&mut e, item_list::AddItemKind::Locator);
    let mut t = e.scene.item(target).unwrap().transform.clone();
    t.translation = DVec3::new(1., 5., 0.);
    e.scene.item_mut(target).unwrap().transform = t;
    let mut o = e
        .scene
        .item(a)
        .unwrap()
        .point_op
        .as_deref()
        .unwrap()
        .clone();
    o.kind = OpKind::Align(AlignOp {
        to: AlignTo::Item,
        target,
        axis: 1,
        ..Default::default()
    });
    e.dispatch(Command::SetPointOp {
        item: a,
        settings: Box::new(o),
    })
    .unwrap();
    let set = points(&e, a);
    for (p, q) in set.positions.iter().zip(&set.orientations) {
        let want = (DVec3::new(1., 5., 0.) - *p).normalize();
        assert!((*q * DVec3::Y - want).length() < 1e-9);
    }
}

#[cfg(feature = "physics")]
#[test]
fn expression_writes_attributes_and_positions() {
    let (mut e, _, _, rep) = scene();
    let x = op(&mut e, rep, "expression", |o| {
        o.kind = OpKind::Expression(ExpressionOp {
            attribute: "y".into(),
            text: "@x * 2 + @z".into(),
        });
    })
    .unwrap();
    let set = points(&e, x);
    for p in &set.positions {
        assert!((p.y - (p.x * 2. + p.z)).abs() < 1e-6);
    }
    let mut o = e
        .scene
        .item(x)
        .unwrap()
        .point_op
        .as_deref()
        .unwrap()
        .clone();
    o.kind = OpKind::Expression(ExpressionOp {
        attribute: "y".into(),
        text: "@x +".into(),
    });
    assert!(matches!(&o.kind, OpKind::Expression(ex) if ex.problem().is_some()));
    e.dispatch(Command::SetPointOp {
        item: x,
        settings: Box::new(o),
    })
    .unwrap();
    let set = points(&e, x);
    assert!(
        set.positions.iter().all(|p| p.y == 0.),
        "a bad text changes nothing"
    );
}

#[test]
fn the_points_level_shows_the_chain_and_its_links() {
    let (mut e, p, g, rep) = scene();
    let a = op(&mut e, rep, "transform", |_| {}).unwrap();
    let falloff = e
        .scene
        .add_falloff_item(
            None,
            ShapeWeights::new(Falloff::Linear(LinearFalloff::default()), Vec::new()).unwrap(),
        )
        .unwrap();
    let mut o = e
        .scene
        .item(a)
        .unwrap()
        .point_op
        .as_deref()
        .unwrap()
        .clone();
    o.falloff = falloff;
    e.dispatch(Command::SetPointOp {
        item: a,
        settings: Box::new(o),
    })
    .unwrap();
    let b = op(&mut e, rep, "filter", |_| {}).unwrap();
    let graph = operandi_core::nodes::points_graph::build(&e.scene, rep).unwrap();
    let keys: Vec<String> = graph.nodes.iter().map(|n| n.key.to_string()).collect();
    let k = |id: u64| format!("item:{id}");
    assert_eq!(keys, [k(g), k(a), k(b), k(rep), k(falloff), k(p)]);
    let wires: Vec<(String, String)> = graph
        .wires
        .iter()
        .map(|w| (w.from.to_string(), w.to.to_string()))
        .collect();
    for (from, to) in [
        (format!("{}.points", k(g)), format!("{}.points", k(a))),
        (format!("{}.points", k(a)), format!("{}.points", k(b))),
        (format!("{}.points", k(b)), format!("{}.points", k(rep))),
        (
            format!("{}.falloff", k(falloff)),
            format!("{}.falloff", k(a)),
        ),
        (format!("{}.mesh", k(p)), format!("{}.prototype", k(rep))),
    ] {
        assert!(
            wires.contains(&(from.clone(), to.clone())),
            "{from} -> {to}"
        );
    }
    let answer =
        command_line::run_line(&mut e, &format!("operandi.graph.query level:points:{rep}"))
            .expect("headless")
            .unwrap()
            .unwrap();
    let v: serde_json::Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(v["domain"], "points");
    assert_eq!(v["nodes"].as_array().unwrap().len(), 6);
    let levels = command_line::run_line(&mut e, "operandi.graph.levels")
        .expect("headless")
        .unwrap()
        .unwrap();
    assert!(levels.contains(&format!("points:{rep}")));
}
