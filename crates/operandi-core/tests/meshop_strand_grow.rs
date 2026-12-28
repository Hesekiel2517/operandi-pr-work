//! Grow Strands as a Mesh Stack op (`strand.grow`): strands out of the
//! surface as polylines, with their roots and the distance along them in
//! weight maps.
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use operandi_core::meshop_strand_grow::{ALONG_MAP, GUIDES_MAP, ROOTS_MAP};
use operandi_core::physics_cloth::{PIN_MAP, set_weights, weighted_points};
use serde_json::json;

fn grown(values: serde_json::Value) -> operandi_core::Mesh {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "strand.grow", values);
    ok(&e, id)
}

#[test]
fn strands_grow_out_of_the_surface_as_polylines() {
    let m = grown(json!({ "count": 30, "segments": 6, "length": 0.2, "lengthRandom": 0.0 }));
    // The cube's six quads stay; thirty polylines of seven points follow.
    assert_eq!(m.faces.len(), 6 + 30);
    assert_eq!(m.vertices.len(), 8 + 30 * 7);
    for f in 6..m.faces.len() {
        assert!(m.is_polyline(f), "strand {f} is a polyline");
        let v = &m.faces[f].vertices;
        let (root, tip) = (m.vertices[v[0] as usize], m.vertices[v[6] as usize]);
        // On the unit cube's surface: one coordinate at ±0.5.
        let on_face = root.to_array().iter().any(|c| (c.abs() - 0.5).abs() < 1e-9);
        assert!(on_face, "root {root:?} is on the cube");
        let long = root.distance(tip);
        assert!(
            (long - 0.2).abs() < 1e-6,
            "a straight strand is its length: {long}"
        );
        // It leaves outwards.
        assert!(tip.length() > root.length(), "strand {f} grows out");
    }
}

#[test]
fn the_same_seed_grows_the_same_strands() {
    let a = grown(json!({ "count": 12, "seed": 4 }));
    let b = grown(json!({ "count": 12, "seed": 4 }));
    let c = grown(json!({ "count": 12, "seed": 5 }));
    assert_eq!(a.vertices, b.vertices);
    assert_ne!(a.vertices, c.vertices);
}

#[test]
fn roots_and_the_distance_along_are_weight_maps() {
    let m = grown(json!({
        "count": 5, "segments": 4, "keepSurface": false, "pinRoots": true
    }));
    assert_eq!(m.faces.len(), 5, "only the strands");
    assert_eq!(weighted_points(&m, ROOTS_MAP), vec![0, 5, 10, 15, 20]);
    let pins = weighted_points(&m, PIN_MAP);
    assert_eq!(pins, vec![0, 1, 5, 6, 10, 11, 15, 16, 20, 21]);
    let along = &m.attributes.typed_maps[ALONG_MAP].points;
    assert_eq!(along[&0], vec![0.0]);
    assert_eq!(along[&4], vec![1.0]);
    assert_eq!(along[&2], vec![0.5]);
}

#[test]
fn curls_wind_round_the_line_and_lean_turns_strands_down() {
    let straight = grown(json!({ "count": 8, "lengthRandom": 0.0 }));
    let curly = grown(json!({ "count": 8, "lengthRandom": 0.0, "curlRadius": 0.01 }));
    let leaning = grown(json!({ "count": 8, "lengthRandom": 0.0, "lean": 1.0 }));
    let tips = |m: &operandi_core::Mesh| -> Vec<glam::DVec3> {
        (6..m.faces.len())
            .map(|f| m.vertices[*m.faces[f].vertices.last().unwrap() as usize])
            .collect()
    };
    let moved = (tips(&straight).iter().zip(tips(&curly)))
        .map(|(a, b)| a.distance(b))
        .fold(0.0, f64::max);
    assert!(
        moved > 0.005 && moved < 0.011,
        "the curl moves tips by its radius: {moved}"
    );
    let lower = (tips(&straight).iter().zip(tips(&leaning))).all(|(a, b)| b.y <= a.y + 1e-9);
    assert!(lower, "leaning strands end lower");
}

/// Each strand's points, root first (after the cube's six quads).
fn strands(m: &operandi_core::Mesh) -> Vec<Vec<glam::DVec3>> {
    (6..m.faces.len())
        .map(|f| {
            m.faces[f]
                .vertices
                .iter()
                .map(|&v| m.vertices[v as usize])
                .collect()
        })
        .collect()
}

#[test]
fn a_density_map_grows_strands_only_where_it_is_weighted() {
    let mut base = cube();
    let top: Vec<u32> = (0..base.vertices.len() as u32)
        .filter(|&v| base.vertices[v as usize].y > 0.0)
        .collect();
    set_weights(&mut base, "Dense", &top, true);
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "strand.grow",
        json!({ "count": 200, "densityMap": "Dense" }),
    );
    let m = ok(&e, id);
    let roots: Vec<f64> = strands(&m).iter().map(|s| s[0].y).collect();
    assert_eq!(roots.len(), 200, "every strand still grows");
    assert!(roots.iter().all(|&y| y > -0.5 + 1e-9), "none on the bottom");
    let on_top = roots.iter().filter(|&&y| (y - 0.5).abs() < 1e-9).count();
    // The top has weight 1 everywhere; each side fades from 1 to 0, so
    // holds a quarter of the top's share: 1 / (1 + 4 / 4).
    assert!(on_top > 70 && on_top < 130, "about half on top: {on_top}");
}

#[test]
fn every_nth_strand_is_a_guide() {
    let m = grown(json!({ "count": 10, "segments": 4, "guideEvery": 3, "keepSurface": false }));
    assert_eq!(weighted_points(&m, GUIDES_MAP), vec![0, 15, 30, 45]);
    let none = grown(json!({ "count": 10 }));
    assert!(!none.attributes.typed_maps.contains_key(GUIDES_MAP));
}

#[test]
fn clump_gathers_tips_and_frizz_shakes_them_but_not_the_roots() {
    let base = json!({ "count": 60, "lengthRandom": 0.0, "length": 0.3 });
    let mut clumped = base.clone();
    clumped["clumps"] = json!(5);
    clumped["clump"] = json!(1.0);
    let mut frizzy = base.clone();
    frizzy["frizz"] = json!(0.02);
    let (plain, clumped, frizzy) = (grown(base), grown(clumped), grown(frizzy));
    // At full clump each strand takes its centre's shape from its own
    // root, so the tips stay apart by the roots' gaps.
    let shape = |m: &operandi_core::Mesh, i: usize| {
        let s = &strands(m)[i];
        *s.last().unwrap() - s[0]
    };
    for i in 5..60 {
        let own = shape(&clumped, i);
        let like_a_centre = (0..5).any(|c| shape(&clumped, c).distance(own) < 1e-9);
        assert!(like_a_centre, "strand {i} takes a centre's shape");
    }
    for (a, b) in strands(&plain).iter().zip(strands(&frizzy)) {
        assert_eq!(a[0], b[0], "roots stay put");
        let moved = a.last().unwrap().distance(*b.last().unwrap());
        assert!(
            moved <= 0.02 * 3f64.sqrt() + 1e-9,
            "tips move by Frizz at most: {moved}"
        );
    }
    assert_ne!(plain.vertices, frizzy.vertices);
}
