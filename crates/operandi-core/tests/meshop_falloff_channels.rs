//! A falloff item's values as channels (meshop_falloff_channels.rs): they
//! read and set by name, hold keys, and every op the falloff is linked
//! into, on any mesh, follows the animated value.
use crate::mesh_stack_tools::{add, add_falloff, cube, ok, with_base};
use glam::DVec3;
use operandi_core::animation;
use operandi_core::channels::{self, ChannelValue, Target};
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_core::*;
use serde_json::json;

fn line(e: &mut Editor, text: &str) -> Option<String> {
    match command_line::run_line(e, text).expect("a headless command line") {
        Ok(answer) => answer,
        Err(err) => panic!("{text}: {err}"),
    }
}

fn ball() -> Falloff {
    Falloff::Radial(RadialFalloff {
        center: DVec3::ZERO,
        size: DVec3::splat(2.),
        ..Default::default()
    })
}

/// How far a Push moved the cube's first corner (its weight × 0.1).
fn moved(e: &Editor, mesh: u64) -> f64 {
    (ok(e, mesh).vertices[0] - cube().vertices[0]).length()
}

/// A cube with a Push shaped by a Radial falloff item.
fn pushed() -> (Editor, u64, u64) {
    let (mut e, id) = with_base(cube());
    let op = add(
        &mut e,
        id,
        "xfrm.push.item",
        json!({ "dist": 0.1 * 3f64.sqrt() }),
    );
    let f = add_falloff(&mut e, op, ball());
    (e, id, f)
}

fn radial(e: &Editor, f: u64) -> RadialFalloff {
    match e
        .scene
        .item(f)
        .unwrap()
        .falloff
        .as_ref()
        .unwrap()
        .layers
        .first
    {
        Falloff::Radial(r) => r,
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_kind_has_its_own_channels() {
    let (mut e, _, f) = pushed();
    let names = channels::names(&e.scene, Target::Item(f));
    for n in ["cenX", "sizeZ", "shape", "solidCore"] {
        assert!(names.contains(&n), "{n} in {names:?}");
    }
    for n in ["startX", "axis", "noiseScale", "easeIn"] {
        assert!(!names.contains(&n), "{n} not in {names:?}");
    }
    // Every one resolves to the falloff table, not another item table.
    for n in &names {
        assert!(channels::find(&e.scene, Target::Item(f), n).is_some());
    }
    // A Linear falloff has Start, End and Symmetric instead.
    let mut layers = e
        .scene
        .item(f)
        .unwrap()
        .falloff
        .as_ref()
        .unwrap()
        .layers
        .clone();
    layers.first = Falloff::Linear(Default::default());
    e.dispatch(Command::MeshOpFalloff(Box::new(FalloffEdit::Set {
        falloff: f,
        layers,
    })))
    .unwrap();
    let names = channels::names(&e.scene, Target::Item(f));
    for n in ["startX", "endZ", "symmetric", "shape"] {
        assert!(names.contains(&n), "{n} in {names:?}");
    }
    assert!(!names.contains(&"cenX"));
    // The Custom shape's In and Out show only with that shape.
    line(
        &mut e,
        &format!("item.channel name:shape value:Custom item:{f}"),
    );
    let names = channels::names(&e.scene, Target::Item(f));
    assert!(names.contains(&"easeIn") && names.contains(&"easeOut"));
}

#[test]
fn a_script_sets_a_value_as_one_undo_step() {
    let (mut e, id, f) = pushed();
    let before = moved(&e, id);
    let steps = e.history.undo.len();
    line(
        &mut e,
        &format!("item.channel name:sizeX value:20 item:{f}"),
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(radial(&e, f).size.x, 20.);
    assert!(
        moved(&e, id) > before,
        "a wider ball weighs the corner more"
    );
    assert_eq!(
        channels::find(&e.scene, Target::Item(f), "sizeX")
            .and_then(|c| (c.get)(&e.scene, Target::Item(f))),
        Some(ChannelValue::Float(20.))
    );
    // Bad values are refused and change nothing.
    assert!(
        command_line::run_line(
            &mut e,
            &format!("item.channel name:solidCore value:2 item:{f}")
        )
        .unwrap()
        .is_err()
    );
    assert!(
        command_line::run_line(
            &mut e,
            &format!("item.channel name:shape value:Curve item:{f}")
        )
        .unwrap()
        .is_err()
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(radial(&e, f).size.x, 2.);
}

#[test]
fn keys_animate_the_falloff_and_every_op_that_uses_it() {
    let (mut e, one, f) = pushed();
    // A second mesh's Push linked to the same falloff (MSF-21).
    e.scene.new_mesh().unwrap();
    let two = e.scene.items.iter().rev().find(|i| i.is_mesh()).unwrap().id;
    e.scene.item_mut(two).unwrap().mesh = cube().into();
    let op2 = add(
        &mut e,
        two,
        "xfrm.push.item",
        json!({ "dist": 0.1 * 3f64.sqrt() }),
    );
    e.dispatch(Command::MeshOpFalloff(Box::new(FalloffEdit::Link {
        op: op2,
        falloff: f,
    })))
    .unwrap();
    for n in ["sizeX", "shape", "solidCore"] {
        assert!(animation::keyable(&e.scene, f, n), "{n} keyable");
    }
    assert!(animation::keyable_channels(&e.scene, f).contains(&"sizeX".to_owned()));

    let key = format!("operandi.key.set channels:{f}:sizeX");
    line(&mut e, &key);
    let small = moved(&e, one);
    line(&mut e, "operandi.time.set frame:24");
    line(
        &mut e,
        &format!("item.channel name:sizeX value:20 item:{f}"),
    );
    line(&mut e, &key);
    let big = moved(&e, one);
    assert!(big > small + 1e-3, "{big} > {small}");

    line(&mut e, "operandi.time.set frame:12");
    let mid = radial(&e, f).size.x;
    assert!(mid > 2. && mid < 20., "posed between the keys: {mid}");
    let at_mid = moved(&e, one);
    assert!(at_mid > small && at_mid < big, "{small} < {at_mid} < {big}");
    assert!(
        (moved(&e, two) - at_mid).abs() < 1e-12,
        "the shared user follows"
    );

    line(&mut e, "operandi.time.set frame:0");
    assert_eq!(radial(&e, f).size.x, 2.);
    assert!((moved(&e, one) - small).abs() < 1e-12);
    assert!((moved(&e, two) - small).abs() < 1e-12);

    // The keys save and reopen with the scene.
    let mut reopened = Editor {
        scene: persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap(),
        ..Default::default()
    };
    line(&mut reopened, "operandi.time.set frame:12");
    assert_eq!(radial(&reopened, f).size.x, mid);
}

#[test]
fn choices_key_stepped() {
    let (mut e, _, f) = pushed();
    let key = format!("operandi.key.set channels:{f}:shape");
    line(&mut e, &key);
    line(&mut e, "operandi.time.set frame:10");
    line(
        &mut e,
        &format!("item.channel name:shape value:Smooth item:{f}"),
    );
    line(&mut e, &key);
    assert!(animation::is_stepped(
        &e.scene,
        &animation::ChannelKey::new(f, "shape")
    ));
    line(&mut e, "operandi.time.set frame:5");
    assert_eq!(radial(&e, f).shape, FalloffShape::Linear);
    line(&mut e, "operandi.time.set frame:10");
    assert_eq!(radial(&e, f).shape, FalloffShape::Smooth);
}

#[test]
fn a_group_has_no_value_channels() {
    let (mut e, id, _) = pushed();
    let op = {
        let s = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
        operandi_core::mesh_stack_editor::OpRef {
            item: id,
            op: s.ops[0].id,
        }
    };
    e.dispatch(Command::MeshOpFalloff(Box::new(FalloffEdit::AddGroup {
        op,
    })))
    .unwrap();
    let group = e
        .scene
        .items
        .iter()
        .rev()
        .find(|i| i.falloff.as_ref().is_some_and(|f| f.is_group()))
        .unwrap()
        .id;
    let names = channels::names(&e.scene, Target::Item(group));
    assert!(
        !names.contains(&"sizeX") && !names.contains(&"shape"),
        "{names:?}"
    );
}
