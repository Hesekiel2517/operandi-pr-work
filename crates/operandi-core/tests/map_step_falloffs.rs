//! Falloffs on the vertex map and UV steps of the Mesh Stack (#3074),
//! against the measured numbers of MAP-FALLOFFS.md (MFO-xx): a strip of 4
//! quads, points at x 0 to 4, a linear falloff weighing 1 .75 .5 .25 0.
use crate::mesh_stack_tools::{add, add_falloff, ok, only, with_base};
use glam::{DVec2, DVec3, DVec4};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_tool_chain::FalloffEdit;
use operandi_core::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const W: [f64; 5] = [1., 0.75, 0.5, 0.25, 0.];

/// Point `i` is at (i, 0, 0) and point `5 + i` at (i, 0, 1).
fn strip() -> Mesh {
    let mut m = Mesh::default();
    for z in [0., 1.] {
        for x in 0..5 {
            m.vertices.push(DVec3::new(f64::from(x), 0., z));
        }
    }
    for i in 0..4u32 {
        m.faces.push(Face {
            vertices: vec![i, i + 1, i + 6, i + 5],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        });
    }
    m.validate().unwrap();
    m
}

fn fade() -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::ZERO,
        end: DVec3::new(4., 0., 0.),
        ..Default::default()
    })
}

/// `base` through one step with the falloff, on `picked` only if given.
fn run(base: &Mesh, id: &str, values: Value, picked: Option<&str>) -> Mesh {
    let (mut e, item) = with_base(base.clone());
    let op = add(&mut e, item, id, values);
    if let Some(picked) = picked {
        only(&mut e, op, picked);
    }
    add_falloff(&mut e, op, fade());
    ok(&e, item)
}

fn weights(m: &Mesh) -> Vec<Option<f64>> {
    let map = &m.attributes.point_weights["W"];
    (0..5).map(|v| map.get(&v).copied()).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn set_weight_multiplies_its_value() {
    let mut old = strip();
    let every = (0..10).map(|v| (v, 0.4)).collect::<BTreeMap<u32, f64>>();
    old.attributes.point_weights.insert("W".into(), every);
    let set = |base: &Mesh, value: f64, additive: bool| {
        let values = json!({ "MapName": "W", "MapValue": value, "Additive": additive });
        weights(&run(base, "setvmap.weight.item", values, None))
    };
    // MFO-05: not blended from the old value. MFO-07: a 0 is written too.
    assert_eq!(set(&old, 1., false), W.map(Some));
    assert_eq!(set(&strip(), -0.5, false), W.map(|w| Some(-0.5 * w)));
    // MFO-06, with no limit at 1.
    for (got, want) in set(&old, 1., true).iter().zip([1.4, 1.15, 0.9, 0.65, 0.4]) {
        assert!(near(got.unwrap(), want), "{got:?} {want}");
    }
    // MFO-08: only the picked points.
    let values = json!({ "MapName": "W" });
    let m = run(&strip(), "setvmap.weight.item", values, Some("1"));
    assert_eq!(weights(&m), [None, Some(0.75), None, None, None]);
}

#[test]
fn a_falloff_switched_off_changes_nothing() {
    // MFO-09.
    let (mut e, item) = with_base(strip());
    let op = add(
        &mut e,
        item,
        "setvmap.weight.item",
        json!({ "MapName": "W" }),
    );
    let falloff = add_falloff(&mut e, op, fade());
    let off = FalloffEdit::SetRow {
        op,
        falloff,
        enable: Some(false),
        invert: None,
        blend: None,
    };
    e.dispatch(Command::MeshOpFalloff(Box::new(off))).unwrap();
    assert_eq!(weights(&ok(&e, item)), [Some(1.); 5]);
}

#[test]
fn set_rgb_multiplies_the_colour_and_alpha_only_when_asked() {
    let mut old = strip();
    let every = (0..10).map(|v| (v, DVec4::new(0.2, 0., 0., 0.4)));
    let every = every.collect::<BTreeMap<u32, DVec4>>();
    old.attributes.point_colors.insert("C".into(), every);
    let set = |kind: u32, follows: bool, additive: bool| {
        let values = json!({
            "MapName": "C", "MapValue_R": 1., "MapValue_G": 0.5, "MapValue_A": 0.8,
            "IncludeAlpha": kind, "AlphaUsesFalloff": follows, "Additive": additive,
        });
        let m = run(&old, "setvmap.rgb.item", values, None);
        (0..5)
            .map(|v| m.attributes.point_colors["C"][&v])
            .collect::<Vec<_>>()
    };
    let check = |got: Vec<DVec4>, want: &dyn Fn(f64) -> DVec4| {
        for (c, w) in got.into_iter().zip(W) {
            assert!(c.abs_diff_eq(want(w), 1e-9), "{c} {}", want(w));
        }
    };
    // MFO-20, MFO-21.
    check(set(0, true, false), &|w| DVec4::new(w, 0.5 * w, 0., 1.));
    check(set(1, false, false), &|w| DVec4::new(w, 0.5 * w, 0., 0.8));
    check(set(1, true, false), &|w| {
        DVec4::new(w, 0.5 * w, 0., 0.8 * w)
    });
    check(set(1, true, true), &|w| {
        DVec4::new(0.2 + w, 0.5 * w, 0., 0.8 * w)
    });
}

#[test]
fn set_edge_weight_takes_the_average_of_the_two_ends() {
    let mut old = strip();
    old.attributes.creases = [(2, 3), (3, 4)]
        .map(|(a, b)| MeshCrease { a, b, weight: 0.3 })
        .to_vec();
    let m = run(&old, "setvmap.subd.item", json!({ "MapValue": 1. }), None);
    let weight = |a: u32, b: u32| {
        let found = m.attributes.creases.iter().find(|c| (c.a, c.b) == (a, b));
        found.map(|c| c.weight)
    };
    // MFO-30: .875 .625 .375, in place of the old value.
    assert_eq!(
        [weight(0, 1), weight(1, 2), weight(2, 3)],
        [0.875, 0.625, 0.375].map(Some)
    );
    assert_eq!(weight(1, 6), Some(0.75));
    // MFO-31: an end at 0 leaves the edge as it was.
    assert_eq!([weight(3, 4), weight(4, 9)], [Some(0.3), None]);
}

#[test]
fn set_seam_needs_both_ends_above_zero() {
    // MFO-32: 13 edges, less the three that touch x = 4.
    let m = run(
        &strip(),
        "setvmap.seam.item",
        json!({ "MapName": "S" }),
        None,
    );
    let sets = &m.attributes.edge_sets;
    let (_, seam) = sets.iter().find(|(k, _)| k.ends_with('S')).unwrap();
    assert_eq!(seam.len(), 10);
    assert!(seam.contains(&(2, 3)) && !seam.contains(&(3, 4)));
}

/// The strip with a lopsided UV map, so a relax moves it.
fn lopsided() -> Mesh {
    let mut m = strip();
    let uv = |v: u32| {
        let p = m.vertices[v as usize];
        Some(DVec2::new(p.x * p.x / 16., p.z * (0.2 + 0.1 * p.x)))
    };
    let rows: Vec<Vec<_>> = m
        .faces
        .iter()
        .map(|f| f.vertices.iter().map(|&v| uv(v)).collect())
        .collect();
    m.uv_maps.insert("Texture".into(), rows);
    m
}

#[test]
fn a_relax_goes_part_of_the_way() {
    // MFO-50; Spring (0) and UV Unwrap and Relax are ours, MFO-51, MFO-53.
    let base = lopsided();
    let mut steps: Vec<(&str, Value)> = (0..4)
        .map(|mode| ("uv.relax.item", json!({ "mode": mode, "iter": 20 })))
        .collect();
    let relax_only = json!({ "enableU": false, "relaxiter": 20 });
    steps.push(("uv.pelt.item", relax_only));
    for (id, values) in steps {
        let (mut e, item) = with_base(base.clone());
        add(&mut e, item, id, values.clone());
        let relaxed = ok(&e, item);
        let weighed = run(&base, id, values.clone(), None);
        let mut moved = 0.;
        for (f, face) in base.faces.iter().enumerate() {
            for (c, &v) in face.vertices.iter().enumerate() {
                let at = |m: &Mesh| m.uv_maps["Texture"][f][c].unwrap();
                let (old, full) = (at(&base), at(&relaxed));
                let want = old.lerp(full, W[v as usize % 5]);
                assert!(at(&weighed).abs_diff_eq(want, 1e-9), "{id} {values} {v}");
                moved += old.distance(full);
            }
        }
        assert!(moved > 0.01, "{id} {values}: the relax moves something");
    }
}

#[test]
fn steps_that_ignore_a_falloff_say_so() {
    // MFO-40, MFO-52.
    for id in ["uv.create.item", "uv.unwrap.item", "setvmap.vnorm.item"] {
        let (mut e, item) = with_base(strip());
        let op = add(&mut e, item, id, json!({}));
        let result = |e: &Editor| {
            let item = e.scene.item(item).unwrap();
            e.mesh_stack.current(&e.scene, item).unwrap()
        };
        let plain = result(&e).mesh.clone();
        add_falloff(&mut e, op, fade());
        let r = result(&e);
        assert!(*r.mesh == *plain, "{id}");
        let OpStatus::Noted(notes) = &r.statuses[0] else {
            panic!("{id}: {:?}", r.statuses)
        };
        let says = notes
            .iter()
            .any(|n| n.text.contains("Falloffs don't change"));
        assert!(says, "{id}: {notes:?}");
    }
}
