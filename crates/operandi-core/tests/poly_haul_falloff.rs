//! Poly Haul under a falloff (FET-56..61): Extrude, Offset and Bevel go by
//! each corner's own weight, the other modes ignore it.
use glam::{DVec3, dvec3};
use operandi_core::*;

const POLYGON: HaulTarget = HaulTarget::Polygon(0);

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: Default::default(),
        part: None,
        material_label: None,
        smooth: false,
    }
}

/// Two unit squares along X. Points 0 to 2 at Y 0, 3 to 5 at Y 1; polygon 0
/// is the left square, facing +Z.
fn strip() -> Mesh {
    let mut m = Mesh::default();
    for y in 0..2 {
        for x in 0..3 {
            m.vertices.push(dvec3(f64::from(x), f64::from(y), 0.));
        }
    }
    m.faces = vec![face(vec![0, 1, 4, 3]), face(vec![1, 2, 5, 4])].into();
    m
}

/// Weights by X: `at[0]` at X 0, and so on.
fn by_x(m: &Mesh, at: [f64; 3]) -> Vec<f64> {
    m.vertices
        .iter()
        .map(|p| at[p.x.round() as usize])
        .collect()
}

fn haul(m: &Mesh, mode: PolyHaulMode, target: HaulTarget, by: f64, w: Option<&[f64]>) -> Mesh {
    let amount = HaulAmount {
        offset: by,
        inset: by,
        vector: DVec3::X * by,
        ..Default::default()
    };
    let r = poly_haul_mode_weighted(m, &[], mode, target, amount, w).unwrap();
    r.mesh.validate().unwrap();
    assert!(r.mesh.attributes.degenerate_faces.is_empty());
    r.mesh
}

fn has(m: &Mesh, p: DVec3) -> bool {
    m.vertices.iter().any(|q| q.distance(p) < 1e-9)
}

fn counts(m: &Mesh) -> (usize, usize) {
    (m.vertices.len(), m.faces.len())
}

fn triangles(m: &Mesh) -> usize {
    m.faces.iter().filter(|f| f.vertices.len() == 3).count()
}

/// FET-56: each corner goes its own share along the polygon's normal, up or
/// down, and full weight is the plain haul.
#[test]
fn extrude_and_offset_go_by_each_corners_weight() {
    let m = strip();
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    for by in [0.295, -0.2] {
        let w = by_x(&m, [1., 0.5, 0.]);
        let r = haul(&m, PolyHaulMode::Extrude, POLYGON, by, Some(&w));
        assert_eq!(counts(&r), (10, 6));
        for y in [0., 1.] {
            assert!(has(&r, dvec3(0., y, by)) && has(&r, dvec3(1., y, by / 2.)));
        }
        // On a box, Offset stretches the sides.
        let top = (0..6).find(|&f| cube.normal(f).y > 0.9).unwrap() as u32;
        let w: Vec<f64> = (cube.vertices.iter())
            .map(|p| if p.x > 0. { 1. } else { 0.5 })
            .collect();
        let target = HaulTarget::Polygon(top);
        let r = haul(&cube, PolyHaulMode::Offset, target, by, Some(&w));
        assert_eq!(counts(&r), (8, 6));
        assert!(has(&r, dvec3(0.5, 0.5 + by, 0.5)));
        assert!(has(&r, dvec3(-0.5, 0.5 + by / 2., 0.5)));
        for mode in [PolyHaulMode::Extrude, PolyHaulMode::Offset] {
            let whole = haul(&cube, mode, target, by, Some(&[1.; 8]));
            assert_eq!(whole, haul(&cube, mode, target, by, None), "{mode:?}");
        }
    }
}

/// FET-57, FET-58: a corner of weight 0 keeps its point, the sides there
/// become triangles, and a side with two such corners gets no polygon.
#[test]
fn a_corner_without_weight_keeps_its_point() {
    let m = strip();
    let w = by_x(&m, [1., 0., 0.]);
    for mode in [PolyHaulMode::Extrude, PolyHaulMode::Bevel] {
        let r = haul(&m, mode, POLYGON, 0.2, Some(&w));
        assert_eq!((counts(&r), triangles(&r)), ((8, 5), 2), "{mode:?}");
        assert_eq!(r.faces[1], m.faces[1], "the neighbour stays");
    }
    // Three corners at 0: two triangles, two sides without a polygon.
    let mut w = vec![0.; 6];
    w[0] = 0.5;
    let r = haul(&m, PolyHaulMode::Extrude, POLYGON, 0.2, Some(&w));
    assert_eq!((counts(&r), triangles(&r)), ((7, 4), 2));
    assert!(has(&r, dvec3(0., 0., 0.1)));
}

/// Offset's mixed case: walls on some sides, others stretch. A stretched side
/// the falloff doesn't reach must not join the polygon to its neighbour.
#[test]
fn offset_keeps_a_square_side_it_does_not_reach() {
    let m = segmented_cube(DVec3::ZERO, DVec3::ONE, [3, 3, 3]).unwrap();
    let third = 1. / 3.;
    let corner = (0..m.faces.len())
        .find(|&f| m.center(f).distance(dvec3(-third, 0.5, third)) < 1e-9)
        .unwrap() as u32;
    let target = HaulTarget::Polygon(corner);
    let w: Vec<f64> = (m.vertices.iter())
        .map(|p| f64::from(u8::from(p.x > -0.4)))
        .collect();
    let r = haul(&m, PolyHaulMode::Offset, target, 0.2, Some(&w));
    // The wall on the far X side is whole; the one along Z is a triangle.
    assert_eq!(r.faces.len(), 54 + 2);
    assert!(has(&r, dvec3(-third / 2., 0.7, 0.5)));
    assert!(has(&r, dvec3(-0.5, 0.5, 0.5)));
}

/// FET-59 (ours) to FET-61: with no weight at all nothing changes.
#[test]
fn no_weight_changes_nothing() {
    let m = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let w = [0.; 8];
    let (a, b) = m.edges()[0];
    let point = HaulTarget::Point {
        point: 0,
        polygon: m
            .faces
            .iter()
            .position(|f| f.vertices.contains(&0))
            .unwrap() as u32,
    };
    for (mode, target) in [
        (PolyHaulMode::Extrude, POLYGON),
        (PolyHaulMode::Offset, POLYGON),
        (PolyHaulMode::Bevel, POLYGON),
        (PolyHaulMode::Bevel, HaulTarget::Edge(a, b)),
        (PolyHaulMode::Bevel, point),
    ] {
        assert_eq!(haul(&m, mode, target, 0.1, Some(&w)), m, "{mode:?}");
    }
}

/// Bevel: a polygon's corners, an edge's ends (FET-60), a point (FET-61).
#[test]
fn bevel_goes_by_the_weight_of_corners_ends_and_points() {
    let m = strip();
    let w = by_x(&m, [1., 0.5, 0.]);
    let r = haul(&m, PolyHaulMode::Bevel, POLYGON, 0.2, Some(&w));
    assert!(has(&r, dvec3(0.2, 0.2, 0.)) && has(&r, dvec3(0.9, 0.1, 0.)));

    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap();
    let at = |p: DVec3| {
        let near = |q: &DVec3| q.distance(p) < 1e-9;
        cube.vertices.iter().position(near).unwrap() as u32
    };
    // The top edge along X at Z 0.5.
    let (a, b) = (at(dvec3(-0.5, 0.5, 0.5)), at(DVec3::splat(0.5)));
    let edge = HaulTarget::Edge(a, b);
    let mut w = vec![1.; 8];
    w[a as usize] = 0.5;
    let r = haul(&cube, PolyHaulMode::Bevel, edge, 0.1, Some(&w));
    assert_eq!(counts(&r), (10, 7));
    assert!(has(&r, dvec3(-0.5, 0.45, 0.5)) && has(&r, dvec3(0.5, 0.4, 0.5)));
    w[a as usize] = 0.;
    let r = haul(&cube, PolyHaulMode::Bevel, edge, 0.1, Some(&w));
    assert_eq!((counts(&r), triangles(&r)), ((9, 7), 1));

    let polygon = cube.faces.iter().position(|f| f.vertices.contains(&a));
    let point = HaulTarget::Point {
        point: a,
        polygon: polygon.unwrap() as u32,
    };
    w[a as usize] = 0.5;
    let half = haul(&cube, PolyHaulMode::Bevel, point, 0.1, Some(&w));
    assert_eq!(half, haul(&cube, PolyHaulMode::Bevel, point, 0.05, None));
}

/// The table: Scale, Split, Tear, Slide and Remove run as without one.
#[test]
fn the_other_modes_ignore_it() {
    let m = segmented_cube(DVec3::ZERO, DVec3::ONE, [3, 3, 3]).unwrap();
    let w: Vec<f64> = m.vertices.iter().map(|p| p.x + 0.5).collect();
    let ring = &m.faces[0].vertices;
    let edge = HaulTarget::Edge(ring[0], ring[1]);
    let amount = HaulAmount {
        scale: 0.5,
        position: 0.3,
        vector: m.vertices[ring[2] as usize] - m.vertices[ring[1] as usize],
        ..Default::default()
    };
    for (mode, target) in [
        (PolyHaulMode::Scale, POLYGON),
        (PolyHaulMode::Scale, edge),
        (PolyHaulMode::Split, POLYGON),
        (PolyHaulMode::Tear, edge),
        (PolyHaulMode::Slide, edge),
        (PolyHaulMode::Remove, edge),
    ] {
        let run = |w: Option<&[f64]>| {
            let vector = amount.vector * 0.3;
            let amount = HaulAmount { vector, ..amount };
            let r = poly_haul_mode_weighted(&m, &[], mode, target, amount, w);
            r.unwrap().mesh
        };
        assert_ne!(run(None), m, "{mode:?}");
        assert_eq!(run(Some(&w)), run(None), "{mode:?}");
    }
}

/// In the editor: a haul of a picked polygon, the falloff moved afterwards,
/// one undo. With Symmetry both sides go by their own weights.
#[test]
fn a_haul_follows_the_falloff_and_undoes_in_one_step() {
    for symmetric in [false, true] {
        let mut e = Editor::default();
        e.dispatch(Command::NewMesh).unwrap();
        let m = segmented_cube(DVec3::ZERO, DVec3::ONE, [3, 3, 3]).unwrap();
        e.scene.active_mut().unwrap().mesh = m.into();
        e.synchronize_identities().unwrap();
        e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
        if symmetric {
            e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
        }
        let start = e.scene.active().unwrap().mesh.clone();
        let third = 1. / 3.;
        let target = (0..start.faces.len())
            .find(|&f| start.center(f).distance(dvec3(third, 0.5, 0.)) < 1e-9)
            .unwrap() as u32;
        // Full at Z 1/6, half at Z -1/6.
        let along = |from: f64, to: f64| {
            let falloff = LinearFalloff {
                start: DVec3::Z * from,
                end: DVec3::Z * to,
                ..Default::default()
            };
            Command::SpatialFalloff(Some(falloff.into()))
        };
        e.dispatch(along(third / 2., -third * 1.5)).unwrap();
        e.dispatch(Command::Activate(Tool::PolyHaul)).unwrap();
        let mut p = e.session.live.as_ref().unwrap().params.clone();
        p.poly_haul_mode = PolyHaulMode::Extrude;
        p.poly_haul_target = HaulTarget::Polygon(target);
        p.poly_haul_offset = 0.2;
        e.dispatch(Command::Preview(p)).unwrap();
        let sides: &[f64] = if symmetric { &[1., -1.] } else { &[1.] };
        for side in sides {
            let m = &e.scene.active().unwrap().mesh;
            assert!(has(m, dvec3(side * 0.5, 0.7, third / 2.)), "{side}");
            assert!(has(m, dvec3(side * 0.5, 0.6, -third / 2.)), "{side}");
        }
        e.dispatch(along(-third / 2., third * 1.5)).unwrap();
        for side in sides {
            let m = &e.scene.active().unwrap().mesh;
            assert!(has(m, dvec3(side * 0.5, 0.6, third / 2.)), "{side}");
            assert!(has(m, dvec3(side * 0.5, 0.7, -third / 2.)), "{side}");
        }
        e.dispatch(Command::Drop).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert!(e.scene.active().unwrap().mesh == start);
    }
}
