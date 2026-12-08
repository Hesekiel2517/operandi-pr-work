//! Cable Geometry as a Mesh Stack op (`cable.geometry`, from qkCableKit).
use crate::mesh_stack_tools::{add, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;

/// A mesh holding one line element per point list.
fn lines(paths: &[&[DVec3]], kind: CurveKind) -> Mesh {
    let mut m = Mesh::default();
    for pts in paths {
        let first = m.vertices.len() as u32;
        m.vertices.extend_from_slice(pts);
        let ids: Vec<u32> = (first..m.vertices.len() as u32).collect();
        let f = m.faces.len();
        m = curve_commands::make_curve(&m, &ids, false).unwrap().0;
        m.attributes.representations[f] = PolygonRepresentation::Polyline {
            closed: false,
            curve: kind,
        };
    }
    m
}

fn straight(n: usize, length: f64) -> Vec<DVec3> {
    (0..n)
        .map(|i| DVec3::new(0., 0., length * i as f64 / (n - 1) as f64))
        .collect()
}

/// The largest distance of a point from the Z axis.
fn reach(m: &Mesh) -> f64 {
    m.vertices
        .iter()
        .map(|p| DVec3::new(p.x, p.y, 0.).length())
        .fold(0., f64::max)
}

#[test]
fn cable_geometry_turns_a_polyline_into_a_closed_tube() {
    let (mut e, id) = with_base(lines(&[&straight(5, 0.1)], CurveKind::Line));
    add(&mut e, id, "cable.geometry", json!({ "stripEnds": 0 }));
    let m = ok(&e, id);
    assert!(!m.has_polylines(), "the drawn path goes");
    assert!(m.faces.len() > 12 * 4);
    // 3 mm by default, a little over for the area-true faceting.
    assert!((0.003..0.0032).contains(&reach(&m)), "{}", reach(&m));
    // Every edge is shared by exactly two polygons: closed.
    let mut uses = std::collections::BTreeMap::new();
    for f in m.faces.iter() {
        for k in 0..f.vertices.len() {
            let (a, b) = (f.vertices[k], f.vertices[(k + 1) % f.vertices.len()]);
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    assert!(uses.values().all(|&n| n == 2));
}

#[test]
fn cable_geometry_keeps_curves_and_reads_the_radius_map() {
    let mut base = lines(&[&straight(5, 0.1)], CurveKind::Line);
    let map: std::collections::BTreeMap<u32, f64> = (0..5).map(|v| (v, 1.5)).collect();
    base.attributes
        .point_weights
        .insert("cable_radius".into(), map);
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "cable.geometry",
        json!({ "keepCurves": true, "stripEnds": 0 }),
    );
    let m = ok(&e, id);
    assert!(m.is_polyline(0), "Keep Curves keeps the path");
    assert!((0.0015..0.0016).contains(&reach(&m)), "{}", reach(&m));
}

#[test]
fn cable_geometry_follows_a_drawn_curve_to_its_end_points() {
    let pts = [
        DVec3::ZERO,
        DVec3::new(0.03, 0., 0.04),
        DVec3::new(0.07, 0., 0.04),
        DVec3::new(0.1, 0., 0.),
    ];
    let (mut e, id) = with_base(lines(&[&pts], CurveKind::BSpline));
    add(
        &mut e,
        id,
        "cable.geometry",
        json!({ "stripEnds": 0, "edgeWidth": 0 }),
    );
    let m = ok(&e, id);
    // Open caps' centres sit on the end control points.
    let near = |q: DVec3| m.vertices.iter().any(|p| (*p - q).length() < 1e-9);
    assert!(near(pts[0]) && near(pts[3]));
}

#[test]
fn cable_geometry_builds_a_sheath_with_wires_from_wire_radius() {
    let end = DVec3::new(0., 0., 0.1);
    let wire = |x: f64| {
        [
            end,
            end + DVec3::new(x * 0.5, 0., 0.03),
            end + DVec3::new(x, 0., 0.06),
        ]
    };
    let (a, b) = (wire(0.02), wire(-0.02));
    let base = lines(&[&straight(5, 0.1), &a, &b], CurveKind::Line);
    let (mut e, id) = with_base(base);
    let op = add(
        &mut e,
        id,
        "cable.geometry",
        json!({ "wireRadius": 0.001, "stripEnds": 1, "subdivide": 4 }),
    );
    // Assign Slots: the step notes the order, the command writes it, and
    // the note goes.
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    let suggested =
        operandi_core::meshop_cable_geometry::slot_suggestion(r.statuses.last()).unwrap();
    let line = format!("cable.assignSlots deformer:op:{}:{}", op.item, op.op);
    command_line::run_line(&mut e, &line)
        .expect("headless")
        .unwrap();
    let values = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0]
        .kind
        .values();
    assert_eq!(values["slotOrder"], json!(suggested));
    let m = ok(&e, id);
    assert!(
        command_line::run_line(&mut e, &line)
            .expect("headless")
            .is_err(),
        "nothing left to assign"
    );
    let mats: std::collections::BTreeSet<&str> =
        m.faces.iter().map(|f| f.material.as_str()).collect();
    assert!(mats.contains("Default Core 1"), "{mats:?}");
    assert!(mats.contains("Default Core 2"));
    assert!(mats.contains("Copper"), "the wires' free ends are stripped");
}

#[test]
fn cable_geometry_writes_subdivision_polygons() {
    let (mut e, id) = with_base(lines(&[&straight(5, 0.1)], CurveKind::Line));
    add(
        &mut e,
        id,
        "cable.geometry",
        json!({ "output": 2, "stripEnds": 0 }),
    );
    let m = ok(&e, id);
    assert!(
        (0..m.faces.len())
            .all(|f| m.attributes.representations.get(f)
                == Some(&PolygonRepresentation::CatmullClark))
    );
}

#[test]
fn cable_geometry_profiles_and_reopens() {
    let (mut e, id) = with_base(lines(&[&straight(5, 0.1)], CurveKind::Line));
    add(
        &mut e,
        id,
        "cable.geometry",
        json!({ "profile": 1, "profileAspect": 2.0, "stripEnds": 0 }),
    );
    let m = ok(&e, id);
    assert!(
        m.faces.iter().any(|f| f.vertices.len() == 3),
        "caps of triangles"
    );
    let xs = m.vertices.iter().map(|p| p.x.abs()).fold(0., f64::max);
    let ys = m.vertices.iter().map(|p| p.y.abs()).fold(0., f64::max);
    assert!(xs > 1.8 * ys, "twice as wide as high: {xs} {ys}");
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    let stack = |s: &Scene| s.item(id).unwrap().mesh_stack.clone().unwrap();
    assert_eq!(stack(&back).ops.len(), 1);
    assert_eq!(stack(&back).ops[0].kind, stack(&e.scene).ops[0].kind);
}

#[test]
fn cable_geometry_with_no_curves_passes_the_mesh_through() {
    let (mut e, id) = with_base(Mesh::default());
    add(&mut e, id, "cable.geometry", json!({}));
    assert!(ok(&e, id).faces.is_empty());
}

fn with_material(m: &Mesh, name: &str) -> usize {
    m.faces.iter().filter(|f| f.material == name).count()
}

#[test]
fn cable_geometry_bundles_cables_and_wraps_the_built_in_tie() {
    let (mut e, id) = with_base(lines(&[&straight(5, 0.2)], CurveKind::Line));
    add(
        &mut e,
        id,
        "cable.geometry",
        json!({ "stripEnds": 0, "bundleCount": 3, "tieSpacing": 0.05, "output": 1 }),
    );
    let m = ok(&e, id);
    let ties = with_material(&m, "ZipTie");
    assert!(ties > 0, "the built-in tie is stamped");
    for k in 1..=3 {
        assert!(
            with_material(&m, &format!("Default Cable {k}")) > 0,
            "cable {k} is named"
        );
    }
    // Three cables of 3 mm, packed: wider than one.
    assert!(reach(&m) > 0.006, "{}", reach(&m));
    // Ties stay faces when the cables are subdivision surfaces.
    let reps = &m.attributes.representations;
    for (f, face) in m.faces.iter().enumerate() {
        let want = if face.material == "ZipTie" {
            PolygonRepresentation::Face
        } else {
            PolygonRepresentation::Subdivs
        };
        assert_eq!(reps[f], want);
    }
}

#[test]
fn cable_geometry_bundles_keep_their_counts_when_the_guide_bends() {
    // The same 5 cm segments, turned 20° at every point (a cable bending
    // in a sim keeps its length).
    let mut bent = vec![DVec3::ZERO];
    for i in 0..4 {
        let a = (20. * i as f64).to_radians();
        let last = bent[bent.len() - 1];
        bent.push(last + 0.05 * DVec3::new(a.sin(), 0., a.cos()));
    }
    let count = |pts: &[DVec3]| {
        let (mut e, id) = with_base(lines(&[pts], CurveKind::Line));
        add(
            &mut e,
            id,
            "cable.geometry",
            json!({
                "stripEnds": 0, "bundleCount": 7, "tieSpacing": 0.05,
                "tieOffset": 0.025, "bundleTwist": 180, "subdivide": 4
            }),
        );
        let m = ok(&e, id);
        (m.vertices.len(), m.faces.len())
    };
    assert_eq!(count(&straight(5, 0.2)), count(&bent));
}

#[test]
fn cable_geometry_stamps_a_users_tie_and_drops_the_template() {
    let mut base = lines(&[&straight(5, 0.2)], CurveKind::Line);
    // A 10 x 10 x 4 mm box round the origin, tagged as the tie.
    let first = base.vertices.len() as u32;
    for z in [-0.002, 0.002] {
        for (x, y) in [
            (-0.005, -0.005),
            (0.005, -0.005),
            (0.005, 0.005),
            (-0.005, 0.005),
        ] {
            base.vertices.push(DVec3::new(x, y, z));
        }
    }
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let mut faces: Vec<Face> = base.faces.iter().cloned().collect();
    for q in quads {
        faces.push(Face {
            vertices: q.iter().map(|&i| first + i).collect(),
            material: "MyTie".into(),
            part: Some("qk_tie".into()),
            ..faces[0].clone()
        });
    }
    base.faces = faces.into();
    base.attributes
        .representations
        .resize(base.faces.len(), PolygonRepresentation::Face);
    let (mut e, id) = with_base(base);
    add(
        &mut e,
        id,
        "cable.geometry",
        json!({
            "stripEnds": 0, "bundleCount": 3, "tieSpacing": 0.05,
            "tieFitDiameter": 0.01, "tieMaterial": "Nylon"
        }),
    );
    let m = ok(&e, id);
    assert!(
        m.faces.iter().all(|f| f.part.as_deref() != Some("qk_tie")),
        "the template goes"
    );
    let ties = with_material(&m, "Nylon");
    assert!(ties > 0 && ties.is_multiple_of(6), "{ties}");
    assert_eq!(with_material(&m, "MyTie"), 0, "Tie Material wins");
}
