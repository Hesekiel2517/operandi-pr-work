//! Edge Relax on plain edge chains (AL2-04, provisional ER-Q01).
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

/// A grid `w` quads wide and 2 tall; the middle row of points (`w + 1` of
/// them, starting at index `w + 1`) is the chain, moved by `bump`.
fn grid(w: u32, bump: impl Fn(u32, DVec3) -> DVec3) -> Mesh {
    let mut vertices = Vec::new();
    for y in 0..3 {
        for x in 0..=w {
            let p = DVec3::new(x as f64, y as f64, 0.);
            vertices.push(if y == 1 { bump(x, p) } else { p });
        }
    }
    let mut faces = Vec::new();
    for y in 0..2 {
        for x in 0..w {
            let v = (w + 1) * y + x;
            faces.push(face(&[v, v + 1, v + w + 2, v + w + 1]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn chain_edges(w: u32) -> Vec<(u32, u32)> {
    (0..w).map(|x| (w + 1 + x, w + 2 + x)).collect()
}

fn row(m: &Mesh, w: u32) -> Vec<DVec3> {
    (0..=w).map(|x| m.vertices[(w + 1 + x) as usize]).collect()
}

fn near(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

/// Zig-zag: points 1 and 3 up 0.3, point 2 down 0.3.
fn zig_zag() -> Mesh {
    grid(4, |x, p| match x {
        1 | 3 => p + DVec3::Y * 0.3,
        2 => p - DVec3::Y * 0.3,
        _ => p,
    })
}

#[test]
fn a_zig_zag_keeps_its_ends_and_bulges_the_middle_like_an_arc() {
    let m = zig_zag();
    let out = edge_relax_geometry(&m, &chain_edges(4), 0.).unwrap();
    let (before, after) = (row(&m, 4), row(&out, 4));
    for i in [0, 1, 3, 4] {
        assert!(near(before[i], after[i]), "point {i} moved");
    }
    // The middle sits over the chord's middle, near the circular arc
    // that leaves both inner ends along their end edges.
    let sagitta = (0.3f64.atan() / 2.).tan();
    assert!((after[2].x - 2.).abs() < 1e-9);
    assert!((after[2].y - (1.3 + sagitta)).abs() < 0.01, "{}", after[2]);
    // Nothing outside the chain moves; counts stay.
    assert_eq!(out.faces.len(), m.faces.len());
    for (i, (a, b)) in m.vertices.iter().zip(&out.vertices).enumerate() {
        if !(5..10).contains(&i) {
            assert!(near(*a, *b));
        }
    }
}

#[test]
fn straight_ends_put_a_dip_back_on_the_line_keeping_spacing() {
    // A 7-point row with one dip in the middle, and a bump in Z.
    for bump in [DVec3::NEG_Y * 0.5, DVec3::Z * 0.4] {
        let m = grid(6, |x, p| if x == 3 { p + bump } else { p });
        let out = edge_relax_geometry(&m, &chain_edges(6), 0.).unwrap();
        for (x, p) in row(&out, 6).into_iter().enumerate() {
            assert!(near(p, DVec3::new(x as f64, 1., 0.)), "{x}: {p}");
        }
    }
}

#[test]
fn offset_slides_the_inner_ends_out_along_the_end_edges() {
    let m = zig_zag();
    let out = edge_relax_geometry(&m, &chain_edges(4), 0.2).unwrap();
    let (before, after) = (row(&m, 4), row(&out, 4));
    assert!(near(before[0], after[0]) && near(before[4], after[4]));
    let out_along = (before[0] - before[1]).normalize() * 0.2;
    assert!(near(after[1], before[1] + out_along), "{}", after[1]);
    // Reaching past the chain's end is refused.
    assert!(edge_relax_geometry(&m, &chain_edges(4), 1.5).is_err());
}

#[test]
fn short_and_branching_selections_are_refused() {
    let m = zig_zag();
    // Two edges: too short.
    assert!(edge_relax_geometry(&m, &chain_edges(4)[1..3], 0.).is_err());
    // A branch: the chain plus an edge up from its middle.
    let mut branch = chain_edges(4);
    branch.push((7, 12));
    assert!(edge_relax_geometry(&m, &branch, 0.).is_err());
}

/// A tube of `n` quads round, radius 1: ring 0 (points 0..n) at z 0,
/// ring 1 at z 1.
fn tube(n: u32) -> Mesh {
    let mut vertices = Vec::new();
    for z in 0..2 {
        for k in 0..n {
            let a = std::f64::consts::TAU * k as f64 / n as f64;
            vertices.push(DVec3::new(a.cos(), a.sin(), z as f64));
        }
    }
    let faces = (0..n)
        .map(|k| {
            let j = (k + 1) % n;
            face(&[k, j, n + j, n + k])
        })
        .collect::<Vec<_>>();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn ring_edges(n: u32) -> Vec<(u32, u32)> {
    (0..n).map(|k| (k, (k + 1) % n)).collect()
}

#[test]
fn a_closed_loop_puts_a_pushed_point_back_on_its_circle() {
    // ER-Q02 (approved deviation): every point of a loop is relaxed.
    for n in [6, 8, 12] {
        let clean = tube(n);
        let mut pushed = clean.clone();
        pushed.vertices[0] *= DVec3::new(1.4, 1.4, 1.);
        pushed.vertices[0].z = 0.3;
        let out = edge_relax_geometry(&pushed, &ring_edges(n), 0.).unwrap();
        for (k, (a, b)) in clean.vertices.iter().zip(&out.vertices).enumerate() {
            assert!(a.distance(*b) < 1e-9, "n {n}, point {k}: {b}");
        }
        // A clean round loop stays as it is.
        let same = edge_relax_geometry(&clean, &ring_edges(n), 0.).unwrap();
        assert!(
            clean
                .vertices
                .iter()
                .zip(&same.vertices)
                .all(|(a, b)| a.distance(*b) < 1e-9)
        );
    }
}

#[test]
fn a_square_loop_rounds_off_and_a_tiny_loop_is_refused() {
    // The border of the zig-zag grid: a 4 x 2 rectangle of 12 points.
    let m = zig_zag();
    let border = vec![
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 4),
        (4, 9),
        (9, 14),
        (14, 13),
        (13, 12),
        (12, 11),
        (11, 10),
        (10, 5),
        (5, 0),
    ];
    let out = edge_relax_geometry(&m, &border, 0.).unwrap();
    // Corners move in; points off the loop stay.
    assert!(
        out.vertices[0].distance(m.vertices[0]) > 0.1,
        "{}",
        out.vertices[0]
    );
    for i in 6..9 {
        assert!(near(out.vertices[i], m.vertices[i]));
    }
    // A triangle of edges is too small to be a loop.
    let tri = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::Y],
        faces: vec![face(&[0, 1, 2])].into(),
        ..Default::default()
    };
    assert!(edge_relax_geometry(&tri, &[(0, 1), (1, 2), (2, 0)], 0.).is_err());
}

#[test]
fn the_tool_relaxes_a_chain_in_one_undoable_step() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = zig_zag().into();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = chain_edges(4).into();
    e.synchronize_identities().unwrap();
    let before = e.scene.active().unwrap().mesh.to_owned_value();
    e.dispatch(Command::Activate(Tool::EdgeRelax)).unwrap();
    let params = e.session.live.as_ref().unwrap().params.clone();
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let after = e.scene.active().unwrap().mesh.to_owned_value();
    assert!(after.vertices[7].y > 1.3, "{}", after.vertices[7]);
    assert_eq!(e.scene.selection.edges.len(), 4);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.to_owned_value(), before);
}
