//! Strand Tubes as a Mesh Stack op (`strand.tubes`): a thin tube round
//! each polyline, as thick as its "widths", with UVs root to tip.
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use serde_json::json;

fn tubed(grow: serde_json::Value, tubes: serde_json::Value) -> operandi_core::Mesh {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "strand.grow", grow);
    add(&mut e, id, "strand.tubes", tubes);
    ok(&e, id)
}

#[test]
fn each_strand_becomes_a_tube_and_the_lines_go() {
    let m = tubed(
        json!({ "count": 5, "segments": 6, "keepSurface": false, "material": "Hair" }),
        json!({ "sides": 4 }),
    );
    assert!(
        (0..m.faces.len()).all(|f| !m.is_polyline(f)),
        "no lines left"
    );
    assert_eq!(m.faces.len(), 5 * 6 * 4, "spans × sides quads");
    assert_eq!(m.vertices.len(), 5 * 7 * 4, "a ring per point");
    assert!(m.faces.iter().all(|f| f.material == "Hair" && f.smooth));
    let kept = tubed(
        json!({ "count": 5, "segments": 6, "keepSurface": false }),
        json!({ "keepStrands": true }),
    );
    let lines = (0..kept.faces.len())
        .filter(|&f| kept.is_polyline(f))
        .count();
    assert_eq!(lines, 5, "Keep Strands keeps them");
}

#[test]
fn the_tube_is_as_thick_as_the_widths_root_to_tip() {
    let m = tubed(
        json!({ "count": 1, "segments": 4, "keepSurface": false, "lengthRandom": 0.0,
                "width": 0.004, "tipWidth": 0.5, "length": 0.2 }),
        json!({ "sides": 6, "widthScale": 2.0 }),
    );
    let ring = |i: usize| &m.vertices[i * 6..i * 6 + 6];
    let radius = |i: usize| {
        let r = ring(i);
        let centre = r.iter().copied().sum::<glam::DVec3>() / 6.0;
        r.iter().map(|p| p.distance(centre)).sum::<f64>() / 6.0
    };
    // Width 4 mm at the root, 2 mm at the tip, doubled, halved to a radius.
    assert!((radius(0) - 0.004).abs() < 1e-9, "root: {}", radius(0));
    assert!((radius(4) - 0.002).abs() < 1e-9, "tip: {}", radius(4));
}

#[test]
fn uvs_run_round_the_tube_and_from_root_to_tip() {
    let m = tubed(
        json!({ "count": 2, "segments": 3, "keepSurface": false }),
        json!({ "sides": 4, "uvMap": "Hair UV" }),
    );
    let rows = &m.uv_maps["Hair UV"];
    let vs: Vec<f64> = rows.iter().flatten().flatten().map(|uv| uv.y).collect();
    let us: Vec<f64> = rows.iter().flatten().flatten().map(|uv| uv.x).collect();
    assert_eq!(vs.iter().copied().fold(f64::MAX, f64::min), 0.0);
    assert_eq!(vs.iter().copied().fold(f64::MIN, f64::max), 1.0);
    assert!(us.iter().all(|&u| (0.0..=1.0).contains(&u)));
}

#[test]
fn a_mesh_without_lines_passes_through() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "strand.tubes", json!({}));
    assert_eq!(ok(&e, id), cube());
}
