//! Vertex Join of two points that are corners of one polygon but not joined
//! by its edge: the polygon pinches at the merged point instead of the join
//! being refused (Jason, 2026-12-04). Loops left with fewer than three
//! corners go, larger loops stay as their own polygons.
use glam::DVec3;
use operandi_core::*;

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// 3×3 quads in z = 0 facing +z; point `r * 4 + c` sits at (c, r, 0).
fn grid() -> Mesh {
    let mut m = Mesh {
        vertices: (0..16)
            .map(|i| DVec3::new((i % 4) as f64, (i / 4) as f64, 0.))
            .collect(),
        ..Default::default()
    };
    for r in 0..3 {
        for c in 0..3 {
            let i = r * 4 + c;
            m.faces.push(face(vec![i, i + 1, i + 5, i + 4]));
        }
    }
    m.validate().unwrap();
    m
}

fn join(keep_small: bool) -> VertexCommand {
    VertexCommand::Join {
        average: false,
        options: MergeOptions {
            keep_small,
            ..Default::default()
        },
    }
}

fn at(m: &Mesh, p: DVec3) -> u32 {
    m.vertices
        .iter()
        .position(|q| q.distance(p) < 1e-9)
        .unwrap_or_else(|| panic!("no point at {p}")) as u32
}

#[test]
fn joining_opposite_corners_of_a_quad_removes_that_quad() {
    // Points 5 (1, 1) and 10 (2, 2) are opposite corners of the middle quad.
    let (out, sel) = vertex_command_geometry(&grid(), &[5, 10], join(false)).unwrap();
    out.validate().unwrap();
    assert_eq!(out.vertices.len(), 15);
    assert_eq!(out.faces.len(), 8);
    let m = sel[0];
    assert!(out.vertices[m as usize].distance(DVec3::new(2., 2., 0.)) < 1e-12);
    // Every other polygon still has four corners and the six around the old
    // quad now meet at the merged point.
    assert!(out.faces.iter().all(|f| f.vertices.len() == 4));
    assert_eq!(
        out.faces.iter().filter(|f| f.vertices.contains(&m)).count(),
        6
    );
}

#[test]
fn keep_small_keeps_the_pinched_halves_as_lines() {
    let (out, _) = vertex_command_geometry(&grid(), &[5, 10], join(true)).unwrap();
    out.validate().unwrap();
    assert_eq!(out.faces.len(), 10);
    assert_eq!(
        out.faces.iter().filter(|f| f.vertices.len() == 2).count(),
        2
    );
}

#[test]
fn joining_two_corners_of_an_ngon_splits_it_into_two_polygons() {
    // A hexagon fan: points 0..6 round the rim. Joining 0 and 3 pinches it
    // into two triangles that keep its winding.
    let mut mesh = Mesh {
        vertices: (0..6)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 6.;
                DVec3::new(a.cos(), a.sin(), 0.)
            })
            .collect(),
        ..Default::default()
    };
    mesh.faces.push(face((0..6).collect()));
    mesh.validate().unwrap();
    let (out, sel) = vertex_command_geometry(&mesh, &[0, 3], join(false)).unwrap();
    out.validate().unwrap();
    assert_eq!(out.vertices.len(), 5);
    assert_eq!(out.faces.len(), 2);
    assert!(out.faces.iter().all(|f| f.vertices.len() == 3));
    assert!(out.faces.iter().all(|f| f.vertices.contains(&sel[0])));
    for f in 0..out.faces.len() {
        assert!(out.normal(f).z > 0.9, "winding kept");
    }
}

#[test]
fn joining_a_triangles_corners_between_quads_removes_the_triangle() {
    // A quad row with a triangle wedge: quad, triangle, quad.
    //   4───5───6
    //   │  ╱ ╲  │   (5 is shared by both quads and the triangle)
    //   0─1───2─3
    let mut mesh = Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(1., 0., 0.),
            DVec3::new(2., 0., 0.),
            DVec3::new(3., 0., 0.),
            DVec3::new(0., 1., 0.),
            DVec3::new(1.5, 1., 0.),
            DVec3::new(3., 1., 0.),
        ],
        ..Default::default()
    };
    mesh.faces.push(face(vec![0, 1, 5, 4]));
    mesh.faces.push(face(vec![1, 2, 5]));
    mesh.faces.push(face(vec![2, 3, 6, 5]));
    mesh.validate().unwrap();
    let (out, _) = vertex_command_geometry(&mesh, &[1, 2], join(false)).unwrap();
    out.validate().unwrap();
    assert_eq!(out.faces.len(), 2);
    assert!(out.faces.iter().all(|f| f.vertices.len() == 4));
}

#[test]
fn the_editor_join_undoes_and_redoes() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid().into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = vec![5, 10].into();
    let before = Mesh::clone(&e.scene.active().unwrap().mesh);
    e.dispatch(Command::VertexCommand(join(false))).unwrap();
    let after = Mesh::clone(&e.scene.active().unwrap().mesh);
    assert_eq!(after.faces.len(), 8);
    let _ = at(&after, DVec3::new(2., 2., 0.));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(Mesh::clone(&e.scene.active().unwrap().mesh), before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(Mesh::clone(&e.scene.active().unwrap().mesh), after);
}
