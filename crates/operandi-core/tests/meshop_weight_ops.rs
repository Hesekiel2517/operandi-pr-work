//! Grow, Jitter, Remap and Smooth Weight as Mesh Stack ops
//! (meshops-full-pass 2026-12-16, GAPS C-medium). Readings are provisional
//! (GWO-Q1..Q5).
use crate::mesh_stack_tools::{add, add_falloff, cube, ok, only, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;
use std::collections::BTreeMap;

/// `n` quads in a row along X, one metre each: column `i` is points
/// `2i` (z = 0) and `2i + 1` (z = 1).
fn strip(n: u32) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..=n {
        m.vertices.push(DVec3::new(f64::from(i), 0., 0.));
        m.vertices.push(DVec3::new(f64::from(i), 0., 1.));
    }
    for i in 0..n {
        m.faces.push(Face {
            vertices: vec![2 * i, 2 * i + 2, 2 * i + 3, 2 * i + 1],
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

/// `base` with weight map "W" holding `w` for each listed point.
fn weighted(mut base: Mesh, w: &[(u32, f64)]) -> Mesh {
    base.attributes
        .point_weights
        .insert("W".into(), w.iter().copied().collect());
    base
}

fn map(m: &Mesh, name: &str) -> BTreeMap<u32, f64> {
    m.attributes.point_weights[name].clone()
}

fn column(m: &BTreeMap<u32, f64>, i: u32) -> f64 {
    let a = m.get(&(2 * i)).copied().unwrap_or(0.);
    let b = m.get(&(2 * i + 1)).copied().unwrap_or(0.);
    assert!((a - b).abs() < 1e-12, "column {i}: {a} vs {b}");
    a
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn grow_weight_spreads_ring_by_ring() {
    let base = weighted(strip(5), &[(0, 1.), (1, 1.)]);
    // Linear, 2 steps: two columns take the full weight, the third none.
    let (mut e, id) = with_base(base.clone());
    add(
        &mut e,
        id,
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 2.0 }),
    );
    let w = map(&ok(&e, id), "W");
    assert_eq!((column(&w, 1), column(&w, 2), column(&w, 3)), (1., 1., 0.));
    // A fractional last step gives that fraction.
    let (mut e, id) = with_base(base.clone());
    add(
        &mut e,
        id,
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 1.5 }),
    );
    let w = map(&ok(&e, id), "W");
    assert!(close(column(&w, 2), 0.5), "{w:?}");
    // Gradient, 3 steps: fades evenly over 4 rings.
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 3.0, "GrowMethod": 0 }),
    );
    let w = map(&ok(&e, id), "W");
    let got: Vec<f64> = (1..=4).map(|i| column(&w, i)).collect();
    assert!(close(got[0], 0.75) && close(got[1], 0.5) && close(got[2], 0.25));
    assert_eq!(got[3], 0.);
}

#[test]
fn grow_weight_shrinks_and_keeps_to_the_chosen_points() {
    let all: Vec<(u32, f64)> = (2..12).map(|v| (v, 1.)).collect();
    let base = weighted(strip(5), &all);
    let (mut e, id) = with_base(base.clone());
    add(
        &mut e,
        id,
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 1.0, "GrowShrink": 0 }),
    );
    let w = map(&ok(&e, id), "W");
    assert_eq!((column(&w, 1), column(&w, 2)), (0., 1.));
    // Grow with only point 4 chosen: column 2's other point stays put.
    let (mut e, id) = with_base(weighted(strip(5), &[(0, 1.), (1, 1.)]));
    let op = add(
        &mut e,
        id,
        "setvmap.grow",
        json!({ "MapName": "W", "Steps": 3.0 }),
    );
    only(&mut e, op, "4");
    let w = map(&ok(&e, id), "W");
    assert_eq!(w.get(&4), Some(&1.));
    assert_eq!(w.get(&5), None);
    assert_eq!(w.get(&2), None);
}

#[test]
fn grow_weight_with_no_steps_changes_nothing() {
    let base = weighted(strip(2), &[(0, 1.)]);
    let (mut e, id) = with_base(base.clone());
    add(&mut e, id, "setvmap.grow", json!({ "MapName": "W" }));
    assert_eq!(ok(&e, id), base);
}

#[test]
fn jitter_weight_is_random_but_repeatable() {
    let run = |seed: u32| {
        let (mut e, id) = with_base(cube());
        add(
            &mut e,
            id,
            "setvmap.jitter",
            json!({ "MapName": "J", "Seed": seed }),
        );
        map(&ok(&e, id), "J")
    };
    let a = run(7);
    assert_eq!(a.len(), 8);
    assert!(a.values().all(|w| (0. ..1.).contains(w)));
    assert_eq!(a, run(7), "same seed, same weights");
    assert_ne!(a, run(8));
    let distinct: std::collections::BTreeSet<u64> = a.values().map(|w| w.to_bits()).collect();
    assert!(distinct.len() > 4, "{a:?}");
}

#[test]
fn jitter_weight_is_shaped_by_its_falloff() {
    let (mut e, id) = with_base(cube());
    let op = add(&mut e, id, "setvmap.jitter", json!({ "MapName": "J" }));
    // Full at the top (y = 0.5), nothing at the bottom.
    add_falloff(
        &mut e,
        op,
        Falloff::Linear(LinearFalloff {
            start: DVec3::new(0., 0.5, 0.),
            end: DVec3::new(0., -0.5, 0.),
            ..Default::default()
        }),
    );
    let m = ok(&e, id);
    let j = map(&m, "J");
    for (v, p) in m.vertices.iter().enumerate() {
        let v = v as u32;
        if p.y < 0. {
            assert_eq!(j.get(&v), None, "the bottom gets nothing");
        } else {
            assert!(j.contains_key(&v));
        }
    }
}

#[test]
fn remap_weight_maps_one_range_onto_another() {
    let base = weighted(strip(1), &[(0, 0.2), (1, 0.6), (2, 1.5)]);
    // Flipped output: 0.2 -> 0.8, 0.6 -> 0.4, above the range held at 0.
    let (mut e, id) = with_base(base.clone());
    add(
        &mut e,
        id,
        "setvmap.remap",
        json!({ "MapName": "W", "outputMin": 1.0, "outputMax": 0.0 }),
    );
    let w = map(&ok(&e, id), "W");
    assert!(close(w[&0], 0.8) && close(w[&1], 0.4) && close(w[&2], 0.));
    assert_eq!(w.get(&3), None, "a point with no weight stays without");
    // Into a target map, with the input range read from the weights.
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "setvmap.remap",
        json!({ "MapName": "W", "TargetMap": "T", "autoMin": true, "autoMax": true }),
    );
    let m = ok(&e, id);
    let t = map(&m, "T");
    assert!(close(t[&0], 0.) && close(t[&2], 1.));
    assert!(close(t[&1], 0.4 / 1.3));
    assert_eq!(map(&m, "W")[&2], 1.5, "the source map is left alone");
}

#[test]
fn smooth_weight_blurs_towards_the_neighbours() {
    let base = weighted(strip(1), &[(0, 1.)]);
    // One full pass along edges: point 0's neighbours are 1 and 2.
    let (mut e, id) = with_base(base.clone());
    add(
        &mut e,
        id,
        "setvmap.smooth",
        json!({ "MapName": "W", "WeightingType": 1 }),
    );
    let w = map(&ok(&e, id), "W");
    assert_eq!((w[&0], w[&1], w[&2], w[&3]), (0., 0.5, 0.5, 0.));
    // Half strength moves point 0 half way.
    let (mut e, id) = with_base(base.clone());
    add(
        &mut e,
        id,
        "setvmap.smooth",
        json!({ "MapName": "W", "WeightingType": 1, "Weight": 0.5 }),
    );
    assert_eq!(map(&ok(&e, id), "W")[&0], 0.5);
    // Many passes settle near the average.
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "setvmap.smooth",
        json!({ "MapName": "W", "Count": 200, "Weight": 0.5 }),
    );
    let w = map(&ok(&e, id), "W");
    assert!(w.values().all(|&x| (x - 0.25).abs() < 1e-6), "{w:?}");
}

#[test]
fn bad_values_are_refused() {
    for (id, values) in [
        ("setvmap.grow", json!({ "Steps": -1.0 })),
        ("setvmap.grow", json!({ "GrowMethod": 9 })),
        ("setvmap.smooth", json!({ "WeightingType": 4 })),
        ("setvmap.remap", json!({ "inputMax": f64::NAN })),
    ] {
        let (mut e, item) = with_base(cube());
        e.scene.select_item(Some(item));
        e.dispatch(Command::MeshOpCreate(id.into())).unwrap();
        let op = mesh_stack_editor::OpRef {
            item,
            op: e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops[0].id,
        };
        let values = values.as_object().unwrap().clone();
        assert!(
            e.dispatch(Command::MeshOpSet { op, values }).is_err(),
            "{id}"
        );
    }
}
