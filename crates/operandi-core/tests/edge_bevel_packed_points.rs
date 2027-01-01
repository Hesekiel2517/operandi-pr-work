//! A letter cut into a cube with Boolean, then both of its outlines
//! bevelled (Jason, 2026-12-30). The bottom left corner of the "2" has
//! points a few millimetres apart, just where the lines the cut adds to the
//! cube's front meet it. A bevel wider than those gaps made the piece below
//! the 2, and the floor of the cut, cross themselves.
use glam::{DVec2, DVec3};
use operandi_core::*;
use std::collections::BTreeMap;

/// Wider than the gaps, with one segment and with several.
const ROWS: [u32; 3] = [1, 2, 4];
const WIDTHS: [f64; 4] = [0.004, 0.005, 0.01, 0.015];
/// The 2's strokes are 4 cm wide, so their bevels stay apart.
const SIZE: f64 = 0.7;

/// A "2" as a solid from `top` down by `deep`, centred on the Z axis.
fn letter(top: f64, deep: f64) -> Mesh {
    let flat = text::text_geometry(&text::TextParameters {
        text: "2".into(),
        size: SIZE,
        make_uvs: false,
        ..Default::default()
    })
    .unwrap();
    let ends = |f: fn(DVec3, DVec3) -> DVec3| flat.vertices.iter().copied().reduce(f).unwrap();
    let middle = (ends(DVec3::min) + ends(DVec3::max)) / 2.;
    let n = flat.vertices.len() as u32;
    let mut m = Mesh::default();
    for z in [top, top - deep] {
        (m.vertices).extend(flat.vertices.iter().map(|&p| p - middle + DVec3::Z * z));
    }
    let face = &flat.faces[0];
    let ring = &face.vertices;
    let mut faces = vec![ring.clone(), ring.iter().rev().map(|v| v + n).collect()];
    for (k, &a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        faces.push(vec![b, a, a + n, b + n]);
    }
    m.faces = (faces.into_iter())
        .map(|vertices| Face {
            vertices,
            ..face.clone()
        })
        .collect::<Vec<_>>()
        .into();
    m
}

/// A 1 m cube with the 2 cut 10 cm into its front.
fn cut_cube() -> Mesh {
    let mut e = Editor::default();
    let cube = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    let ids = [cube, letter(0.6, 0.2)].map(|m| {
        e.scene.new_mesh().unwrap();
        let item = e.scene.items.last_mut().unwrap();
        item.mesh = m.into();
        item.id
    });
    e.scene.select_item(Some(ids[0]));
    e.dispatch(Command::Boolean(BooleanOptions {
        op: BooleanOp::Subtract,
        drive: DriveMesh::Item,
        item: Some(ids[1]),
        children: false,
        close_holes: false,
    }))
    .unwrap();
    let cut: &Mesh = &e.scene.item(ids[0]).unwrap().mesh;
    cut.clone()
}

fn faces_front(m: &Mesh, f: usize) -> bool {
    m.normal(f).z > 0.999
}

/// Both outlines of the 2: where its walls meet the front and the floor.
fn outlines(m: &Mesh) -> Vec<(u32, u32)> {
    let wall = |f: usize| {
        let corner = |&v: &u32| m.vertices[v as usize].truncate().abs().max_element() < 0.4;
        m.normal(f).z.abs() < 0.01 && m.faces[f].vertices.iter().all(corner)
    };
    let between = |a: usize, b: usize| faces_front(m, a) && wall(b);
    (m.edge_faces().iter())
        .filter(|(_, u)| u.len() == 2 && (between(u[0], u[1]) || between(u[1], u[0])))
        .map(|(&e, _)| e)
        .collect()
}

fn bevel(m: &Mesh, width: f64, rows: u32) -> Mesh {
    let settings = EdgeBevelSettings {
        width,
        rows,
        depth: 100.,
        chamfer: false,
        options: Default::default(),
    };
    let out = edge_bevel_with(m, &outlines(m), &settings, None);
    let out = out.unwrap().mesh;
    out.validate().unwrap();
    out
}

/// The flat pieces of the front and the floor, without the strips.
fn flats(m: &Mesh) -> Vec<usize> {
    let level = |f: usize| {
        let z = m.center(f).z;
        (z - 0.5).abs() < 1e-9 || (z - 0.4).abs() < 1e-9
    };
    (0..m.faces.len())
        .filter(|&f| faces_front(m, f) && level(f))
        .collect()
}

#[test]
fn a_bevel_wider_than_the_gaps_leaves_every_polygon_whole() {
    let cut = cut_cube();
    assert_eq!(flats(&cut).len(), 3, "two pieces of front and the floor");
    for rows in ROWS {
        for width in WIDTHS {
            let out = bevel(&cut, width, rows);
            assert_eq!(flats(&out).len(), 3);
            for f in 0..out.faces.len() {
                let whole = out.surface_triangles(f);
                // Strip pieces under a hundredth of a square centimetre at
                // the packed corner may still be twisted.
                let speck = !flats(&out).contains(&f) && out.faces[f].vertices.len() == 4;
                assert!(
                    whole.is_ok() || (width < 0.005 && speck),
                    "inset {width}, {rows} segments: polygon {f} {whole:?}"
                );
            }
        }
    }
}

#[test]
fn closing_the_points_keeps_the_solid_closed() {
    let cut = cut_cube();
    for rows in ROWS {
        for width in WIDTHS {
            let out = bevel(&cut, width, rows);
            let mut sides: BTreeMap<(u32, u32), i32> = BTreeMap::new();
            for f in out.faces.iter() {
                for (k, &a) in f.vertices.iter().enumerate() {
                    *sides
                        .entry((a, f.vertices[(k + 1) % f.vertices.len()]))
                        .or_default() += 1;
                }
            }
            for (&(a, b), &n) in &sides {
                let back = sides.get(&(b, a));
                assert!(
                    n == 1 && back == Some(&1),
                    "inset {width}, {rows} segments: edge {a}-{b}"
                );
            }
        }
    }
}

/// UVs that run straight across the front still do beside closed points.
#[test]
fn closed_points_keep_their_uvs() {
    let mut cut = cut_cube();
    let flat = |m: &Mesh, v: u32| m.vertices[v as usize].truncate();
    let uvs: Vec<Vec<Option<DVec2>>> = (cut.faces.iter())
        .map(|f| f.vertices.iter().map(|&v| Some(flat(&cut, v))).collect())
        .collect();
    cut.uv_maps.insert("Texture".into(), uvs);
    // Checks every UV and counts the corners without one.
    let missing = |width: f64, rows: u32| {
        let out = bevel(&cut, width, rows);
        let mut missing = 0;
        for f in flats(&out) {
            let uvs = &out.uv_maps["Texture"][f];
            for (&v, uv) in out.faces[f].vertices.iter().zip(uvs) {
                let p = flat(&out, v);
                match uv {
                    Some(uv) => assert!(uv.distance(p) < 1e-6, "{rows} segments: {uv} at {p}"),
                    None => missing += 1,
                }
            }
        }
        missing
    };
    for rows in ROWS {
        // One corner loses its UV at any Inset (not a fold: a point pushed
        // off a nearly parallel edge). Closing points adds no other.
        assert!(missing(0.01, rows) <= missing(0.0005, rows));
    }
}

/// A bevel narrower than the gaps keeps every point.
#[test]
fn a_bevel_inside_the_gaps_is_left_alone() {
    let cut = cut_cube();
    let sides = |m: &Mesh| -> Vec<usize> {
        let mut n: Vec<_> = (flats(m).iter())
            .map(|&f| m.faces[f].vertices.len())
            .collect();
        n.sort_unstable();
        n
    };
    for rows in ROWS {
        assert_eq!(sides(&bevel(&cut, 0.0005, rows)), sides(&cut));
    }
}
