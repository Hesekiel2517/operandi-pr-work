//! #2750: every new polygon of an Edge Bevel or Edge Chamfer loop copies the
//! same side. One of them used to take the cap's material, where the loop's
//! point numbers wrap round.
use glam::DVec3;
use operandi_core::*;
use std::collections::BTreeSet;

const WALL: &str = "Wall";
const CAP: &str = "Cap";

/// An upright prism: `n` walls, then the bottom and the top. `turned` runs
/// the point numbers the other way round it.
fn prism(n: u32, turned: bool) -> Mesh {
    let face = |vertices: Vec<u32>, name: &str| Face {
        vertices,
        uv: None,
        material: name.into(),
        smooth: false,
        part: Some(name.into()),
        material_label: Some(name.into()),
    };
    let ring = |z: f64| {
        (0..n).map(move |i| {
            let turn = std::f64::consts::TAU * f64::from(i) / f64::from(n);
            let turn = if turned { -turn } else { turn };
            DVec3::new(turn.cos(), turn.sin(), z)
        })
    };
    let mut faces: Vec<Face> = (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            face(vec![i, j, j + n, i + n], WALL)
        })
        .collect();
    faces.push(face((0..n).rev().collect(), CAP));
    faces.push(face((n..2 * n).collect(), CAP));
    if turned {
        for f in &mut faces {
            f.vertices.reverse();
        }
    }
    let mut mesh = Mesh {
        vertices: ring(0.).chain(ring(2.)).collect(),
        faces: faces.into(),
        ..Default::default()
    };
    mesh.attributes
        .polygon_sets
        .insert(WALL.into(), (0..n).collect());
    mesh.validate().unwrap();
    mesh
}

/// The loop round the top (`ring` 1) or the bottom (0).
fn rim(n: u32, ring: u32) -> Vec<(u32, u32)> {
    (0..n)
        .map(|i| (i + ring * n, (i + 1) % n + ring * n))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect()
}

fn cut(m: &Mesh, edges: &[(u32, u32)], rows: u32, chamfer: bool) -> Mesh {
    let settings = EdgeBevelSettings {
        width: 0.1,
        rows,
        depth: 100.,
        chamfer,
        options: EdgeBevelOptions::default(),
    };
    edge_bevel_with(m, edges, &settings, None).unwrap().mesh
}

/// The new polygons all copy the wall, whichever way the points run.
#[test]
fn a_loop_round_a_cap_takes_the_walls_material() {
    for (n, ring, turned, chamfer, rows) in [
        (4, 1, false, false, 1),
        (4, 0, true, true, 1),
        (24, 1, false, true, 1),
        (24, 1, true, false, 3),
        (24, 0, false, false, 3),
        (24, 0, true, true, 2),
    ] {
        let what = format!("{n} walls, ring {ring}, turned {turned}, chamfer {chamfer}");
        let m = prism(n, turned);
        let made = cut(&m, &rim(n, ring), rows, chamfer);
        assert_eq!(made.faces.len(), m.faces.len() + (n * rows) as usize);
        let walls = &made.attributes.polygon_sets[WALL];
        for (i, f) in made.faces.iter().enumerate().skip(m.faces.len()) {
            assert_eq!(&*f.material, WALL, "{what}: polygon {i}");
            assert_eq!(f.part.as_deref(), Some(WALL), "{what}: polygon {i}");
            assert!(walls.contains(&(i as u32)), "{what}: polygon {i}");
        }
        // The polygons that were there keep theirs.
        for (old, new) in m.faces.iter().zip(&made.faces) {
            assert_eq!(old.material, new.material, "{what}");
        }
    }
}

/// With as many polygons on both sides, the loop still copies one side.
#[test]
fn a_loop_between_two_bands_copies_one_side() {
    const N: u32 = 8;
    let mut m = prism(N, false);
    // A third ring and a second band on top of the walls.
    m.faces.pop();
    let top: Vec<DVec3> = (0..N)
        .map(|i| m.vertices[(i + N) as usize] * 0.5 + DVec3::Z * 2.)
        .collect();
    m.vertices.extend(top);
    let wall = m.faces[0].clone();
    for i in 0..N {
        let j = (i + 1) % N;
        m.faces.push(Face {
            vertices: vec![i + N, j + N, j + 2 * N, i + 2 * N],
            material: CAP.into(),
            material_label: Some(CAP.into()),
            ..wall.clone()
        });
    }
    m.validate().unwrap();
    let made = cut(&m, &rim(N, 1), 1, true);
    let taken: BTreeSet<String> = made.faces[m.faces.len()..]
        .iter()
        .map(|f| f.material.to_string())
        .collect();
    assert_eq!(taken.len(), 1, "{taken:?}");
}

/// Use Material still wins.
#[test]
fn use_material_names_every_new_polygon() {
    let m = prism(6, false);
    let settings = EdgeBevelSettings {
        width: 0.1,
        rows: 1,
        depth: 100.,
        chamfer: true,
        options: EdgeBevelOptions {
            use_material: true,
            material: "Trim".into(),
            ..Default::default()
        },
    };
    let made = edge_bevel_with(&m, &rim(6, 1), &settings, None)
        .unwrap()
        .mesh;
    assert!(
        made.faces[m.faces.len()..]
            .iter()
            .all(|f| &*f.material == "Trim")
    );
}
