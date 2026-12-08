//! Add Loop's Keep Quads, Split, Cap Sections and Gap, made by Loop
//! Slice's engine (provisional, AL-Q01/AL-Q02).
use glam::DVec3;
use operandi_core::*;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "M".into(),
        material_label: None,
        smooth: false,
        part: None,
    }
}

/// 3×3 grid of unit quads: point `4 * y + x` at (x, y, 0).
fn g3() -> Mesh {
    let mut vertices = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            vertices.push(DVec3::new(x as f64, y as f64, 0.));
        }
    }
    let mut faces = Vec::new();
    for y in 0..3u32 {
        for x in 0..3u32 {
            let v = 4 * y + x;
            faces.push(face(&[v, v + 1, v + 5, v + 4]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// Two quads with a pentagon on top; the ring of edge 0–1 runs up the
/// quads and ends in the pentagon.
fn quads_and_pentagon() -> Mesh {
    let mut m = Mesh::default();
    for (x, z) in [
        (0., 0.),
        (1., 0.),
        (0., 1.),
        (1., 1.),
        (0., 2.),
        (1., 2.),
        (1.3, 2.6),
        (0.5, 3.),
        (-0.3, 2.6),
    ] {
        m.vertices.push(DVec3::new(x, 0., z));
    }
    m.faces.push(face(&[0, 2, 3, 1]));
    m.faces.push(face(&[2, 4, 5, 3]));
    m.faces.push(face(&[5, 4, 8, 7, 6]));
    m
}

fn counts(m: &Mesh) -> (usize, usize) {
    (m.vertices.len(), m.faces.len())
}

/// The x of every point the loop added, rounded and deduplicated.
fn new_xs(before: &Mesh, after: &Mesh) -> Vec<f64> {
    let mut xs: Vec<f64> = after.vertices[before.vertices.len()..]
        .iter()
        .map(|p| (p.x * 1e6).round() / 1e6)
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    xs
}

fn split() -> EdgeInsertOptions {
    EdgeInsertOptions {
        split: true,
        ..Default::default()
    }
}

#[test]
fn keep_quads_changes_nothing_where_the_loop_stops() {
    // AL-Q01 (measured): the pentagon the loop stops in becomes a hexagon
    // with Keep Quads on or off, and an open all-quad ring is unchanged.
    let options = EdgeInsertOptions {
        keep_quads: true,
        ..Default::default()
    };
    for m in [quads_and_pentagon(), g3()] {
        let edge = if m.faces.len() == 3 { (0, 1) } else { (1, 2) };
        let plain = add_loop(&m, edge.0, edge.1, 0.5).unwrap();
        let keep = add_loop_with(&m, edge.0, edge.1, 0.5, &options).unwrap();
        assert!(keep == plain);
    }
    let (pentagon, _) = add_loop(&quads_and_pentagon(), 0, 1, 0.5).unwrap();
    assert!(pentagon.faces.iter().any(|f| f.vertices.len() == 6));
}

#[test]
fn split_takes_the_mesh_apart_along_the_loop() {
    let before = g3();
    let (out, edges) = add_loop_with(&before, 1, 2, 0.5, &split()).unwrap();
    // Each of the loop's 4 points is doubled; 3 quads are cut.
    assert_eq!(counts(&out), (24, 12));
    assert_eq!(new_xs(&before, &out), vec![1.5]);
    assert!(out.edge_counts().values().all(|&n| n <= 2));
    // Both sides' loop edges are new edges: 3 each.
    assert_eq!(edges.len(), 6);
    // No polygon reaches across the cut.
    for f in out.faces.iter() {
        let xs: Vec<f64> = f
            .vertices
            .iter()
            .map(|&v| out.vertices[v as usize].x)
            .collect();
        let lo = xs.iter().cloned().fold(f64::MAX, f64::min);
        let hi = xs.iter().cloned().fold(f64::MIN, f64::max);
        assert!(hi <= 1.5 + 1e-9 || lo >= 1.5 - 1e-9, "{xs:?}");
    }
    // Cap Sections: nothing to cap on an open ring.
    let caps = EdgeInsertOptions {
        cap_sections: true,
        ..split()
    };
    assert_eq!(add_loop_with(&before, 1, 2, 0.5, &caps).unwrap().0, out);
}

#[test]
fn gap_centres_two_loops_on_the_place_and_needs_split() {
    let before = g3();
    let gap = EdgeInsertOptions {
        gap: 0.1,
        ..split()
    };
    let (out, _) = add_loop_with(&before, 1, 2, 0.5, &gap).unwrap();
    assert_eq!(counts(&out), (24, 12));
    assert_eq!(new_xs(&before, &out), vec![1.45, 1.55]);
    // Without Split, Cap Sections and Gap change nothing.
    let loose = EdgeInsertOptions {
        gap: 0.1,
        cap_sections: true,
        ..Default::default()
    };
    let plain = add_loop(&before, 1, 2, 0.5).unwrap();
    assert!(add_loop_with(&before, 1, 2, 0.5, &loose).unwrap() == plain);
    // A gap wider than the edge is refused.
    let wide = EdgeInsertOptions { gap: 2., ..split() };
    assert!(add_loop_with(&before, 1, 2, 0.5, &wide).is_err());
}

#[test]
fn cap_sections_closes_both_sides_of_a_loop_round_a_box() {
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let (a, b) = cube.edges()[0];
    let (plain, _) = add_loop_with(&cube, a, b, 0.5, &split()).unwrap();
    assert_eq!(counts(&plain), (16, 10));
    let caps = EdgeInsertOptions {
        cap_sections: true,
        ..split()
    };
    let (closed, _) = add_loop_with(&cube, a, b, 0.5, &caps).unwrap();
    assert_eq!(counts(&closed), (16, 12));
    assert!(closed.edge_counts().values().all(|&n| n == 2));
}

#[test]
fn both_sides_and_absolute_distance_place_the_split_loops() {
    let before = g3();
    let both = EdgeInsertOptions {
        both_sides: true,
        ..split()
    };
    let (out, _) = add_loop_with(&before, 1, 2, 0.25, &both).unwrap();
    assert_eq!(counts(&out), (32, 15));
    assert_eq!(new_xs(&before, &out), vec![1.25, 1.75]);
    // At the middle the two coincide: one loop.
    let (mid, _) = add_loop_with(&before, 1, 2, 0.5, &both).unwrap();
    assert_eq!(counts(&mid), (24, 12));
    let absolute = EdgeInsertOptions {
        absolute: true,
        distance1: 0.3,
        distance2: 0.1,
        ..both.clone()
    };
    let (out, _) = add_loop_with(&before, 1, 2, 0.5, &absolute).unwrap();
    assert_eq!(new_xs(&before, &out), vec![1.3, 1.9]);
    let from_end = EdgeInsertOptions {
        from_end: true,
        both_sides: false,
        ..absolute
    };
    let (out, _) = add_loop_with(&before, 1, 2, 0.5, &from_end).unwrap();
    assert_eq!(new_xs(&before, &out), vec![1.7]);
}

#[test]
fn split_loop_is_one_undo_step_selects_its_edges_and_refuses_bad_gaps() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = g3().into();
    e.scene.selection.mode = Mode::Edge;
    e.synchronize_identities().unwrap();
    let original = e.scene.clone();
    let bad = EdgeInsertOptions {
        gap: -1.,
        ..split()
    };
    let refused = e.dispatch(Command::AddEdgeLoopWith {
        a: 1,
        b: 2,
        t: 0.5,
        options: bad,
    });
    assert!(refused.is_err());
    assert_eq!(e.scene, original);
    e.dispatch(Command::AddEdgeLoopWith {
        a: 1,
        b: 2,
        t: 0.5,
        options: split(),
    })
    .unwrap();
    let after = e.scene.clone();
    assert_eq!(counts(&after.active().unwrap().mesh), (24, 12));
    assert_eq!(e.scene.selection.edges.len(), 6);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.active().unwrap().mesh,
        original.active().unwrap().mesh
    );
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, after.active().unwrap().mesh);
}
