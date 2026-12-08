//! Straight Skeleton (`poly.skeleton`, after Taz's skeleton kit): the 2D
//! skeleton itself and the four modes on meshes.
use glam::{DVec2, DVec3};
use operandi_core::straight_skeleton::{offset_loops, signed_area, straight_skeleton};
use operandi_core::*;

const EPS: f64 = 1e-9;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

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

fn mesh(points: &[[f64; 3]], faces: &[&[u32]]) -> Mesh {
    Mesh {
        vertices: points.iter().map(|&p| DVec3::from_array(p)).collect(),
        faces: faces.iter().map(|f| face(f.to_vec())).collect(),
        ..Default::default()
    }
}

/// A 4 x 2 rectangle in z = 0 as one polygon, normal +Z.
fn rectangle() -> Mesh {
    mesh(
        &[[0., 0., 0.], [4., 0., 0.], [4., 2., 0.], [0., 2., 0.]],
        &[&[0, 1, 2, 3]],
    )
}

/// A 4 x 4 square with a 2 x 2 hole, as four quads round the hole.
fn frame() -> Mesh {
    mesh(
        &[
            [0., 0., 0.],
            [4., 0., 0.],
            [4., 4., 0.],
            [0., 4., 0.],
            [1., 1., 0.],
            [3., 1., 0.],
            [3., 3., 0.],
            [1., 3., 0.],
        ],
        &[&[0, 1, 5, 4], &[1, 2, 6, 5], &[2, 3, 7, 6], &[3, 0, 4, 7]],
    )
}

fn area_sum(sk: &operandi_core::straight_skeleton::Skeleton2) -> f64 {
    sk.faces
        .iter()
        .map(|f| signed_area(&f.iter().map(|&i| sk.nodes[i].at).collect::<Vec<_>>()))
        .sum()
}

fn mesh_area(m: &Mesh, faces: impl IntoIterator<Item = u32>) -> f64 {
    faces
        .into_iter()
        .map(|f| {
            let v = &m.faces[f as usize].vertices;
            let p0 = m.vertices[v[0] as usize];
            (1..v.len() - 1)
                .map(|k| {
                    (m.vertices[v[k] as usize] - p0)
                        .cross(m.vertices[v[k + 1] as usize] - p0)
                        .length()
                        / 2.
                })
                .sum::<f64>()
        })
        .sum()
}

#[test]
fn square_skeleton_meets_in_the_middle() {
    let sk = straight_skeleton(&[vec![v(0., 0.), v(2., 0.), v(2., 2.), v(0., 2.)]]).unwrap();
    assert_eq!(sk.faces.len(), 4);
    for f in &sk.faces {
        assert_eq!(f.len(), 3, "each face of a square is a triangle: {f:?}");
        let top = sk.nodes[f[2]];
        assert!(top.at.distance(v(1., 1.)) < 1e-9);
        assert!((top.time - 1.).abs() < 1e-9);
    }
    assert!((area_sum(&sk) - 4.).abs() < 1e-9);
}

#[test]
fn rectangle_skeleton_has_a_ridge() {
    let sk = straight_skeleton(&[vec![v(0., 0.), v(4., 0.), v(4., 2.), v(0., 2.)]]).unwrap();
    // Long sides are trapezoids, short sides triangles.
    let sizes: Vec<usize> = sk.faces.iter().map(Vec::len).collect();
    assert_eq!(sizes, vec![4, 3, 4, 3]);
    assert!((area_sum(&sk) - 8.).abs() < 1e-9);
    let ridge: Vec<DVec2> = sk.nodes[4..].iter().map(|n| n.at).collect();
    assert_eq!(ridge.len(), 2);
    for p in ridge {
        assert!((p.y - 1.).abs() < 1e-9 && ((p.x - 1.).abs() < 1e-9 || (p.x - 3.).abs() < 1e-9));
    }
}

#[test]
fn l_shape_skeleton_covers_the_outline() {
    let l = vec![
        v(0., 0.),
        v(4., 0.),
        v(4., 1.),
        v(1., 1.),
        v(1., 4.),
        v(0., 4.),
    ];
    let sk = straight_skeleton(std::slice::from_ref(&l)).unwrap();
    assert_eq!(sk.faces.len(), 6);
    assert!((area_sum(&sk) - signed_area(&l)).abs() < 1e-9);
    for f in &sk.faces {
        let a = signed_area(&f.iter().map(|&i| sk.nodes[i].at).collect::<Vec<_>>());
        assert!(a > 0., "faces run counter-clockwise: {f:?}");
    }
}

#[test]
fn hole_skeleton_covers_the_frame() {
    let outer = vec![v(0., 0.), v(4., 0.), v(4., 4.), v(0., 4.)];
    let hole = vec![v(1., 1.), v(1., 3.), v(3., 3.), v(3., 1.)];
    let sk = straight_skeleton(&[outer, hole]).unwrap();
    assert_eq!(sk.faces.len(), 8);
    assert!((area_sum(&sk) - 12.).abs() < 1e-9);
}

#[test]
fn offset_of_a_square_is_a_smaller_square() {
    let loops = offset_loops(&[vec![v(0., 0.), v(2., 0.), v(2., 2.), v(0., 2.)]], 0.25).unwrap();
    assert_eq!(loops.len(), 1);
    assert!((signed_area(&loops[0]) - 1.5 * 1.5).abs() < 1e-9);
    assert!(
        offset_loops(&[vec![v(0., 0.), v(2., 0.), v(2., 2.), v(0., 2.)]], 1.5)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn offset_splits_a_dumbbell() {
    // Two 4 x 4 squares joined by a 4 long, 1 wide neck.
    let shape = vec![
        v(0., 0.),
        v(4., 0.),
        v(4., 1.5),
        v(8., 1.5),
        v(8., 0.),
        v(12., 0.),
        v(12., 4.),
        v(8., 4.),
        v(8., 2.5),
        v(4., 2.5),
        v(4., 4.),
        v(0., 4.),
    ];
    let sk = straight_skeleton(std::slice::from_ref(&shape)).unwrap();
    assert!((area_sum(&sk) - signed_area(&shape)).abs() < 1e-9);
    let loops = offset_loops(&[shape], 1.).unwrap();
    assert_eq!(loops.len(), 2, "the neck closes: {loops:?}");
    for l in loops {
        assert!((signed_area(&l) - 4.).abs() < 1e-6);
    }
}

#[test]
fn bad_outlines_are_refused() {
    // Clockwise outer.
    assert!(straight_skeleton(&[vec![v(0., 0.), v(0., 2.), v(2., 2.), v(2., 0.)]]).is_err());
    // Bow tie.
    assert!(straight_skeleton(&[vec![v(0., 0.), v(2., 2.), v(2., 0.), v(0., 2.)]]).is_err());
}

#[test]
fn skeleton_mode_replaces_the_polygon() {
    let m = rectangle();
    let out = skeleton_geometry(&m, &[], &SkeletonOptions::default()).unwrap();
    assert_eq!(out.mesh.faces.len(), 4);
    assert_eq!(out.new_faces, vec![0, 1, 2, 3]);
    assert_eq!(out.mesh.vertices.len(), 6);
    assert!((mesh_area(&out.mesh, out.new_faces.clone()) - 8.).abs() < EPS);
    assert!(out.mesh.vertices.iter().all(|p| p.z.abs() < EPS));
    for f in 0..4 {
        assert!(out.mesh.normal(f).z > 0.99);
    }
}

#[test]
fn roof_mode_raises_a_hip_roof() {
    let m = rectangle();
    let o = SkeletonOptions {
        mode: SkeletonMode::Roof,
        scale: 1.,
        ..Default::default()
    };
    let out = skeleton_geometry(&m, &[], &o).unwrap();
    let top = out.mesh.vertices.iter().map(|p| p.z).fold(0., f64::max);
    assert!((top - 1.).abs() < EPS, "ridge at the half width: {top}");
    assert!(out.mesh.vertices[..4].iter().all(|p| p.z.abs() < EPS));
    // 45° slopes: each roof face has √2 times its plan area.
    assert!((mesh_area(&out.mesh, out.new_faces.clone()) - 8. * 2f64.sqrt()).abs() < 1e-6);
}

#[test]
fn roof_with_maximum_height_gets_a_flat_top() {
    let m = rectangle();
    let o = SkeletonOptions {
        mode: SkeletonMode::Roof,
        scale: 1.,
        max_height: 0.5,
        ..Default::default()
    };
    let out = skeleton_geometry(&m, &[], &o).unwrap();
    // Four slopes and one cap.
    assert_eq!(out.mesh.faces.len(), 5);
    let cap = out
        .mesh
        .faces
        .iter()
        .position(|f| {
            f.vertices
                .iter()
                .all(|&p| (out.mesh.vertices[p as usize].z - 0.5).abs() < EPS)
        })
        .expect("a flat cap");
    assert_eq!(out.mesh.faces[cap].vertices.len(), 4);
    assert!(out.mesh.normal(cap).z > 0.99);
    assert!((mesh_area(&out.mesh, [cap as u32]) - 3. * 1.).abs() < EPS);
    // No open seams between the slopes and the cap.
    let mut uses = std::collections::BTreeMap::new();
    for f in out.mesh.faces.iter() {
        let v = &f.vertices;
        for k in 0..v.len() {
            let (a, b) = (v[k], v[(k + 1) % v.len()]);
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    let open = uses.values().filter(|&&n| n == 1).count();
    assert_eq!(open, 4, "only the outline is open");
}

#[test]
fn inset_mode_makes_a_band_and_an_inner_polygon() {
    let m = rectangle();
    let o = SkeletonOptions {
        mode: SkeletonMode::Inset,
        offset: 0.5,
        shift: 0.25,
        ..Default::default()
    };
    let out = skeleton_geometry(&m, &[], &o).unwrap();
    assert_eq!(out.mesh.faces.len(), 5);
    let inner = out
        .mesh
        .faces
        .iter()
        .position(|f| {
            f.vertices
                .iter()
                .all(|&p| (out.mesh.vertices[p as usize].z - 0.25).abs() < EPS)
        })
        .expect("an inner polygon at the shift");
    let a = mesh_area(&out.mesh, [inner as u32]);
    assert!((a - 3. * 1.).abs() < EPS, "inset by 0.5: {a}");
}

#[test]
fn offset_copy_keeps_the_polygon_and_adds_steps() {
    let m = rectangle();
    let o = SkeletonOptions {
        mode: SkeletonMode::OffsetCopy,
        offset: 0.6,
        shift: 0.3,
        steps: 3,
        ..Default::default()
    };
    let out = skeleton_geometry(&m, &[], &o).unwrap();
    assert_eq!(out.mesh.faces.len(), 4);
    assert_eq!(out.new_faces, vec![1, 2, 3]);
    for (k, &f) in out.new_faces.iter().enumerate() {
        let d = 0.2 * (k + 1) as f64;
        let a = mesh_area(&out.mesh, [f]);
        assert!(
            (a - (4. - 2. * d) * (2. - 2. * d)).abs() < 1e-9,
            "step {k}: {a}"
        );
        let z = out.mesh.vertices[out.mesh.faces[f as usize].vertices[0] as usize].z;
        assert!((z - 0.1 * (k + 1) as f64).abs() < 1e-9);
    }
}

#[test]
fn offset_wider_than_the_piece_is_refused() {
    let o = SkeletonOptions {
        mode: SkeletonMode::OffsetCopy,
        offset: 5.,
        ..Default::default()
    };
    assert!(skeleton_geometry(&rectangle(), &[], &o).is_err());
}

#[test]
fn frame_with_a_hole_works_in_every_mode() {
    let m = frame();
    for mode in SkeletonMode::ALL {
        let o = SkeletonOptions {
            mode,
            offset: 0.25,
            max_height: 0.25,
            ..Default::default()
        };
        let out = skeleton_geometry(&m, &[], &o).unwrap_or_else(|e| panic!("{mode:?}: {e}"));
        out.mesh.validate().unwrap();
        assert!(!out.new_faces.is_empty());
        if matches!(mode, SkeletonMode::Skeleton) {
            assert!((mesh_area(&out.mesh, out.new_faces.clone()) - 12.).abs() < EPS);
        }
    }
}

#[test]
fn tilted_piece_keeps_its_plane() {
    // The rectangle stood up in the YZ plane, facing +X.
    let m = mesh(
        &[[1., 0., 0.], [1., 4., 0.], [1., 4., 2.], [1., 0., 2.]],
        &[&[0, 1, 2, 3]],
    );
    let out = skeleton_geometry(&m, &[], &SkeletonOptions::default()).unwrap();
    assert!(out.mesh.vertices.iter().all(|p| (p.x - 1.).abs() < EPS));
    let roof = skeleton_geometry(
        &m,
        &[],
        &SkeletonOptions {
            mode: SkeletonMode::Roof,
            ..Default::default()
        },
    )
    .unwrap();
    let top = roof.mesh.vertices.iter().map(|p| p.x).fold(0., f64::max);
    assert!((top - 2.).abs() < EPS);
}

#[test]
fn only_selected_polygons_change() {
    // Two separate rectangles; only the second is selected.
    let mut m = rectangle();
    m.vertices
        .extend([[0., 5., 0.], [4., 5., 0.], [4., 7., 0.], [0., 7., 0.]].map(DVec3::from_array));
    m.faces.push(face(vec![4, 5, 6, 7]));
    let out = skeleton_geometry(&m, &[1], &SkeletonOptions::default()).unwrap();
    assert_eq!(out.mesh.faces.len(), 5);
    assert_eq!(out.mesh.faces[0].vertices, vec![0, 1, 2, 3]);
    assert_eq!(out.new_faces, vec![1, 2, 3, 4]);
}

#[test]
fn closed_pieces_are_refused() {
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    assert!(skeleton_geometry(&cube, &[], &SkeletonOptions::default()).is_err());
}

/// Shapes with simultaneous events, collinear points and many reflex
/// corners: the faces still tile the outline exactly.
#[test]
fn assorted_outlines_are_tiled_by_their_faces() {
    let mut shapes: Vec<Vec<Vec<DVec2>>> = Vec::new();
    // Regular 32-gon: every corner meets in one node.
    shapes.push(vec![
        (0..32)
            .map(|k| {
                let a = k as f64 / 32. * std::f64::consts::TAU;
                v(a.cos(), a.sin())
            })
            .collect(),
    ]);
    // Five-pointed star.
    shapes.push(vec![
        (0..10)
            .map(|k| {
                let a = k as f64 / 10. * std::f64::consts::TAU;
                let r = if k % 2 == 0 { 2. } else { 0.8 };
                v(r * a.cos(), r * a.sin())
            })
            .collect(),
    ]);
    // Comb: five teeth of width 1 (many events at the same time).
    let mut comb = vec![v(0., 0.), v(9., 0.), v(9., 3.), v(8., 3.)];
    for x in [8., 6., 4., 2.] {
        comb.extend([v(x, 1.), v(x - 1., 1.), v(x - 1., 3.), v(x - 2., 3.)]);
    }
    shapes.push(vec![comb]);
    // Collinear points on a square's sides.
    shapes.push(vec![vec![
        v(0., 0.),
        v(1., 0.),
        v(2., 0.),
        v(2., 1.),
        v(2., 2.),
        v(1., 2.),
        v(0., 2.),
        v(0., 1.),
    ]]);
    // A cross (four reflex corners meeting at once).
    shapes.push(vec![vec![
        v(1., 0.),
        v(2., 0.),
        v(2., 1.),
        v(3., 1.),
        v(3., 2.),
        v(2., 2.),
        v(2., 3.),
        v(1., 3.),
        v(1., 2.),
        v(0., 2.),
        v(0., 1.),
        v(1., 1.),
    ]]);
    // Two holes in a rectangle.
    shapes.push(vec![
        vec![v(0., 0.), v(6., 0.), v(6., 3.), v(0., 3.)],
        vec![v(1., 1.), v(1., 2.), v(2., 2.), v(2., 1.)],
        vec![v(4., 1.), v(4., 2.), v(5., 2.), v(5., 1.)],
    ]);
    for (i, loops) in shapes.iter().enumerate() {
        let sk = straight_skeleton(loops).unwrap_or_else(|e| panic!("shape {i}: {e}"));
        let want: f64 = loops.iter().map(|l| signed_area(l)).sum();
        let got = area_sum(&sk);
        assert!(
            (got - want).abs() < 1e-6,
            "shape {i}: faces {got}, outline {want}"
        );
        for f in &sk.faces {
            let a = signed_area(&f.iter().map(|&n| sk.nodes[n].at).collect::<Vec<_>>());
            assert!(a > -1e-9, "shape {i}: face {f:?} runs backwards");
        }
    }
}
