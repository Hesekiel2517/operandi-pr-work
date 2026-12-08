//! Rounded Cube and Quad Ball (spec rounded-cube-quad-ball-2026-12-02):
//! shape rules that hold for any values. The measured point positions are
//! checked in `primitives_measured.rs` (needs the private specs).
use glam::DVec3;
use operandi_core::*;
use std::collections::HashMap;

/// Every edge is shared by exactly two polygons, used once each way, and
/// no polygon repeats a point.
fn assert_closed(mesh: &Mesh) {
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for face in mesh.faces.iter() {
        let v = &face.vertices;
        let mut seen = v.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), v.len(), "a polygon repeats a point");
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    assert!(edges.values().all(|&n| n == 0), "open or flipped edge");
}

fn bounds(mesh: &Mesh) -> (DVec3, DVec3) {
    mesh.vertices.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    )
}

fn rounded(radius: f64, segments: u32, sharp: bool) -> CubeShape {
    CubeShape {
        rounding: CubeRounding {
            radius,
            segments,
            sharp,
            bulge: 0.,
        },
        ..Default::default()
    }
}

/// RC-02/RC-03: a rounded box keeps its size, is closed, and has rows
/// for each Radius Segment (plus two holding rows when Sharp).
#[test]
fn rounded_cube_keeps_its_size_and_counts() {
    for (segments, sharp, rows) in [(1, true, 3), (3, true, 5), (3, false, 3), (2, true, 4)] {
        let mesh = rounded(0.1, segments, sharp).mesh().unwrap();
        assert_closed(&mesh);
        let (lo, hi) = bounds(&mesh);
        assert!((lo + DVec3::splat(0.5)).abs().max_element() < 1e-12);
        assert!((hi - DVec3::splat(0.5)).abs().max_element() < 1e-12);
        // One segment per side: 2 ends × (rows rings of 4(rows+1) points
        // plus a 4-point cap border).
        let points = 2 * (rows * 4 * (rows + 1) + 4);
        assert_eq!(mesh.vertices.len(), points, "{segments} {sharp}");
        let triangles = mesh.faces.iter().filter(|f| f.vertices.len() == 3).count();
        assert_eq!(triangles, 8 * rows, "three-sided corners");
    }
}

/// RC-04: the Axis turns the corner layout but not the counts or size.
#[test]
fn rounding_axis_turns_the_layout() {
    let meshes: Vec<Mesh> = (0..3)
        .map(|axis| {
            CubeShape {
                axis,
                size: DVec3::new(1., 2., 3.),
                segments: [2, 3, 4],
                ..rounded(0.2, 2, true)
            }
            .mesh()
            .unwrap()
        })
        .collect();
    for mesh in &meshes {
        assert_closed(mesh);
        let (lo, hi) = bounds(mesh);
        assert!((hi - lo - DVec3::new(1., 2., 3.)).abs().max_element() < 1e-12);
    }
    assert_eq!(meshes[0].faces.len(), meshes[1].faces.len());
    assert_ne!(meshes[0].vertices, meshes[1].vertices);
}

/// RC-05 and the edge cases: Radius 0 is the plain box (Bulge does
/// nothing without a Radius), a Radius past half a side stops there, and
/// bad values are refused.
#[test]
fn rounding_edge_cases() {
    let plain = CubeShape {
        segments: [2; 3],
        ..Default::default()
    };
    let bulged = CubeShape {
        rounding: CubeRounding {
            bulge: 0.2,
            ..Default::default()
        },
        ..plain.clone()
    };
    let mesh = bulged.mesh().unwrap();
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (26, 24));
    assert_eq!(mesh.vertices, plain.mesh().unwrap().vertices);

    for radius in [0.5, 0.9] {
        let mesh = rounded(radius, 3, false).mesh().unwrap();
        assert_closed(&mesh);
        let (lo, hi) = bounds(&mesh);
        assert!((hi - lo - DVec3::ONE).abs().max_element() < 1e-9);
        assert!(
            mesh.vertices.iter().all(|p| p.length() < 0.5 + 1e-9),
            "a ball"
        );
    }
    // A flat draft stays one flat polygon.
    let flat = CubeShape {
        size: DVec3::new(1., 0., 1.),
        ..rounded(0.1, 3, true)
    };
    assert_eq!(flat.mesh().unwrap().faces.len(), 1);

    for bad in [
        CubeRounding {
            radius: -0.1,
            ..Default::default()
        },
        CubeRounding {
            segments: 0,
            ..Default::default()
        },
        CubeRounding {
            radius: 0.1,
            bulge: f64::NAN,
            ..Default::default()
        },
    ] {
        let shape = CubeShape {
            rounding: bad,
            ..Default::default()
        };
        assert!(shape.mesh().is_err(), "{bad:?}");
    }
}

/// A bulged rounding is fuller: its corner sticks out further than the
/// plain one, and stays inside the box.
#[test]
fn bulge_fills_the_corner() {
    let corner = |bulge: f64| {
        let mesh = CubeShape {
            rounding: CubeRounding {
                radius: 0.2,
                segments: 3,
                sharp: false,
                bulge,
            },
            ..Default::default()
        }
        .mesh()
        .unwrap();
        assert_closed(&mesh);
        mesh.vertices
            .iter()
            .map(|p| p.x + p.y + p.z)
            .fold(f64::MIN, f64::max)
    };
    assert!(corner(0.5) > corner(0.));
    assert!(corner(0.5) < 1.5);
}

/// QB-01/QB-02: Level L splits each cube side into (L + 1)² quads, every
/// point on one sphere (scaled per axis by the radii).
#[test]
fn quad_ball_levels() {
    let radius = DVec3::new(1., 0.5, 0.25);
    for level in 0..=6u32 {
        let mesh = SphereShape {
            radius,
            level: Some(level),
            quad_ball: true,
            ..Default::default()
        }
        .mesh()
        .unwrap();
        let n = ((level + 1) * (level + 1)) as usize;
        assert_eq!((mesh.vertices.len(), mesh.faces.len()), (6 * n + 2, 6 * n));
        assert!(mesh.faces.iter().all(|f| f.vertices.len() == 4));
        assert_closed(&mesh);
        let distances: Vec<f64> = mesh
            .vertices
            .iter()
            .map(|p| (*p / radius).length())
            .collect();
        let first = distances[0];
        assert!(distances.iter().all(|d| (d - first).abs() < 1e-9));
        assert!(first > 1., "a cage bigger than its radius");
        let uvs = &mesh.uv_maps["Texture"];
        assert_eq!(uvs.len(), mesh.faces.len());
    }
    let too_fine = SphereShape {
        level: Some(7),
        quad_ball: true,
        ..Default::default()
    };
    assert!(too_fine.mesh().is_err());
}

/// The tool: rounding and Quad Ball reach the live shape, Drop then Undo
/// leaves the mesh empty, the next use starts the same way, and Reset
/// puts the starting values back.
#[test]
fn rounding_and_quad_ball_through_the_editor() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.size = DVec3::ONE;
    p.cube_rounding.radius = 0.1;
    p.cube_rounding.segments = 1;
    e.dispatch(Command::Preview(p)).unwrap();
    let mesh = e.scene.active().unwrap().mesh.to_owned_value();
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (104, 114));
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.active().unwrap().mesh.vertices.is_empty());
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    let p = &e.session.live.as_ref().unwrap().params;
    assert_eq!((p.cube_rounding.radius, p.cube_rounding.segments), (0.1, 1));
    e.dispatch(Command::ResetPrimitive).unwrap();
    let p = &e.session.live.as_ref().unwrap().params;
    assert_eq!(p.cube_rounding, CubeRounding::default());
    e.dispatch(Command::Drop).unwrap();

    e.dispatch(Command::Activate(Tool::Sphere)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.radial = Some(RadialParameters {
        radius: DVec3::splat(0.5),
        sides: 8,
        segments: 4,
    });
    p.sphere_level = Some(1);
    p.sphere_quad_ball = true;
    e.dispatch(Command::Preview(p)).unwrap();
    let mesh = e.scene.active().unwrap().mesh.to_owned_value();
    assert_eq!((mesh.vertices.len(), mesh.faces.len()), (26, 24));
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Activate(Tool::Sphere)).unwrap();
    let p = &e.session.live.as_ref().unwrap().params;
    assert_eq!((p.sphere_level, p.sphere_quad_ball), (Some(1), true));
}
