//! A bevelled corner with an unselected edge running nearly in line with one
//! of its bevelled edges, as a Boolean leaves on the face it cuts
//! (2026-12-30). The bevel pushes the corner point off that edge, and the
//! polygon across the edge lost the point's UV and other corner values.
use glam::{DVec2, DVec3};
use operandi_core::*;

/// The corner of the box's top that is bevelled.
const CORNER: DVec3 = DVec3::new(1., -1., 1.);
/// How far up the left side the nearly parallel edge ends: 6° at the corner.
const SPLIT: f64 = 0.2;

/// A 2 m box whose top is split by an edge from `CORNER` to a point `SPLIT`
/// above the corner on its left, and the two top edges at `CORNER`. With
/// `mirrored` the edge is nearly parallel to the other one instead.
fn split_box(mirrored: bool) -> (Mesh, [(u32, u32); 2]) {
    let turn = |x: f64, y: f64| if mirrored { (-y, -x) } else { (x, y) };
    let ring = [
        (-1., -1.),
        (1., -1.),
        (1., 1.),
        (-1., 1.),
        (-1., SPLIT - 1.),
    ];
    let mut m = Mesh::default();
    for z in [1., -1.] {
        (m.vertices).extend(
            ring.map(|(x, y)| turn(x, y))
                .map(|(x, y)| DVec3::new(x, y, z)),
        );
    }
    assert_eq!(m.vertices[1], CORNER);
    let mut polygons = vec![vec![0, 1, 4], vec![1, 2, 3, 4], vec![9, 8, 7, 6, 5]];
    polygons.extend((0..5).map(|i| vec![(i + 1) % 5, i, i + 5, (i + 1) % 5 + 5]));
    if mirrored {
        polygons.iter_mut().for_each(|p| p.reverse());
    }
    let faces: Vec<Face> = (polygons.into_iter())
        .map(|vertices| Face {
            vertices,
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
    m.faces = faces.into();
    m.validate().unwrap();
    assert!(m.normal(0).z > 0.9);
    let flat = |v: &u32| Some(m.vertices[*v as usize].truncate());
    let uvs: Vec<Vec<Option<DVec2>>> = (m.faces.iter())
        .map(|f| f.vertices.iter().map(flat).collect())
        .collect();
    m.uv_maps.insert("Texture".into(), uvs);
    (m, [(0, 1), (1, 2)])
}

#[test]
fn both_polygons_beside_the_edge_keep_the_corners_uv() {
    for mirrored in [false, true] {
        let (m, edges) = split_box(mirrored);
        for rows in [1, 4] {
            let settings = EdgeBevelSettings {
                width: 0.05,
                rows,
                depth: 100.,
                chamfer: false,
                options: Default::default(),
            };
            let out = edge_bevel_with(&m, &edges, &settings, None).unwrap().mesh;
            out.validate().unwrap();
            let at = |v: u32| out.vertices[v as usize];
            let pushed = CORNER + DVec3::new(-0.05, 0.05, 0.);
            let mut seen = 0;
            for (f, uvs) in out.faces.iter().zip(out.uv_maps["Texture"].iter()) {
                if !f.vertices.iter().all(|&v| (at(v).z - 1.).abs() < 1e-9) {
                    continue;
                }
                for (&v, uv) in f.vertices.iter().zip(uvs) {
                    let p = at(v);
                    let case = format!("mirrored {mirrored}, {rows} segments, {p}");
                    let uv = uv.unwrap_or_else(|| panic!("no UV: {case}"));
                    assert!(uv.distance(p.truncate()) < 1e-9, "UV {uv}: {case}");
                    seen += usize::from(p.distance(pushed) < 1e-9);
                }
            }
            assert_eq!(seen, 2, "the corner point, in both polygons");
        }
    }
}
