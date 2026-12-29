//! The corner where three or more rounded strips meet swells smoothly from
//! the strips to its middle, with no dent behind the rim and no spike in the
//! middle (EBK-10..13, issue #2838). Only the points inside the corner
//! moved: No Mitering still has the old surface, in the same layout.
//! The measured cases themselves are in `edge_bevel_corner_measured.rs`.
use glam::{DVec2, DVec3};
use operandi_core::*;

const INSET: f64 = 0.1;

/// How far, in Insets, a point may lie below the strips: the surface between
/// the measured lines is our approximation (EBK-12). The dent was 0.03 deep.
const SLACK: f64 = 0.005;

fn cube() -> Mesh {
    primitive::cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap()
}

fn mesh_of(points: Vec<DVec3>, polygons: Vec<Vec<u32>>) -> Mesh {
    let polygon = |vertices| Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let faces: Vec<Face> = polygons.into_iter().map(polygon).collect();
    Mesh {
        vertices: points,
        faces: faces.into(),
        ..Default::default()
    }
}

fn edges_at(m: &Mesh, at: DVec3) -> Vec<(u32, u32)> {
    let corner = m.vertices.iter().position(|p| p.distance(at) < 1e-9);
    let corner = corner.unwrap() as u32;
    let mut edges = m.edges();
    edges.retain(|&(a, b)| a == corner || b == corner);
    edges
}

fn settings(rows: u32, chamfer: bool, corner: CornerPattern) -> EdgeBevelSettings {
    EdgeBevelSettings {
        width: INSET,
        rows,
        depth: 100.,
        chamfer,
        options: EdgeBevelOptions {
            corner,
            ..Default::default()
        },
    }
}

fn bevel(m: &Mesh, edges: &[(u32, u32)], settings: &EdgeBevelSettings) -> Mesh {
    let out = edge_bevel_with(m, edges, settings, None).unwrap().mesh;
    out.validate().unwrap();
    out
}

/// A pyramid with `n` sides, its tip at (0, 0, 1).
fn pyramid(n: u32) -> Mesh {
    let rim = |i: u32| {
        let turn = std::f64::consts::TAU * f64::from(i) / f64::from(n);
        DVec3::new(turn.cos(), turn.sin(), 0.)
    };
    let mut vertices: Vec<DVec3> = (0..n).map(rim).collect();
    vertices.push(DVec3::Z);
    let mut faces: Vec<Vec<u32>> = (0..n).map(|i| vec![i, (i + 1) % n, n]).collect();
    faces.push((0..n).rev().collect());
    mesh_of(vertices, faces)
}

/// The points inside the cube's rounded corner: past all three strips.
fn inside_cube_corner(m: &Mesh) -> Vec<DVec3> {
    let start = 1. - INSET + 1e-9;
    let mut inside = m.vertices.to_vec();
    inside.retain(|p| p.min_element() > start);
    inside
}

/// How many times the Inset each point lies from the round's center.
fn heights(points: &[DVec3]) -> Vec<f64> {
    let center = DVec3::splat(1. - INSET);
    points.iter().map(|p| p.distance(center) / INSET).collect()
}

#[test]
fn a_cube_corner_swells_from_the_strips_to_its_middle() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for chamfer in [false, true] {
        for rows in 3..=9 {
            let what = format!("chamfer {chamfer}, {rows} segments");
            let out = bevel(
                &m,
                &edges,
                &settings(rows, chamfer, CornerPattern::Balanced),
            );
            let mut points = inside_cube_corner(&out);
            // From the middle outward.
            let off_axis = |p: &DVec3| p.distance(DVec3::splat(p.element_sum() / 3.));
            points.sort_by(|a, b| off_axis(a).total_cmp(&off_axis(b)));
            let heights = heights(&points);
            let top = heights[0];
            assert!(top > 1.02, "{what}: the middle is at {top}");
            for h in heights {
                assert!(h > 1. - SLACK, "{what}: a dent, {h}");
                assert!(h < top + SLACK, "{what}: {h} is above the middle, {top}");
            }
        }
    }
}

/// The largest turn, in degrees, between neighboring polygons whose points
/// all lie within `reach` of `tip`.
fn sharpest_turn(m: &Mesh, tip: DVec3, reach: f64) -> f64 {
    use std::collections::BTreeMap;
    let normal = |f: &Face| {
        let p = |i: usize| m.vertices[f.vertices[i % f.vertices.len()] as usize];
        let sum: DVec3 = (0..f.vertices.len()).map(|i| p(i).cross(p(i + 1))).sum();
        sum.normalize()
    };
    let mut sides: BTreeMap<(u32, u32), DVec3> = BTreeMap::new();
    let mut sharpest = 0f64;
    let near = |f: &&Face| {
        let mut points = f.vertices.iter();
        points.all(|&v| m.vertices[v as usize].distance(tip) < reach)
    };
    for f in m.faces.iter().filter(near) {
        let (n, len) = (normal(f), f.vertices.len());
        for i in 0..len {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % len]);
            if let Some(other) = sides.insert((a.min(b), a.max(b)), n) {
                sharpest = sharpest.max(n.angle_between(other).to_degrees());
            }
        }
    }
    sharpest
}

#[test]
fn no_spike_is_left_in_the_middle() {
    let shapes = [
        ("cube", cube(), DVec3::ONE),
        ("five sides", pyramid(5), DVec3::Z),
    ];
    for (name, m, tip) in shapes {
        let edges = edges_at(&m, tip);
        let turn = |corner| {
            let out = bevel(&m, &edges, &settings(16, false, corner));
            let nearest = out.vertices.iter().map(|p| p.distance(tip));
            let nearest = nearest.fold(f64::MAX, f64::min);
            sharpest_turn(&out, tip, nearest + 0.4 * INSET)
        };
        let (smooth, old) = (
            turn(CornerPattern::Balanced),
            turn(CornerPattern::NoMitering),
        );
        assert!(smooth < 0.6 * old, "{name}: turns {smooth}, was {old}");
    }
}

#[test]
fn only_points_inside_the_corner_move() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for rows in 2..=7 {
        let new = bevel(&m, &edges, &settings(rows, false, CornerPattern::Balanced));
        let patch = bevel(&m, &edges, &settings(rows, false, CornerPattern::Patch));
        let old = bevel(
            &m,
            &edges,
            &settings(rows, false, CornerPattern::NoMitering),
        );
        assert_eq!(new.vertices, patch.vertices, "Default and Patch agree");
        let polygons =
            |m: &Mesh| -> Vec<Vec<u32>> { m.faces.iter().map(|f| f.vertices.to_vec()).collect() };
        assert_eq!(polygons(&new), polygons(&old), "{rows} segments");
        let mut moved = 0;
        for (a, b) in new.vertices.iter().zip(old.vertices.iter()) {
            let step = a.distance(*b);
            if step > 1e-9 {
                moved += 1;
                assert!(a.min_element() > 1. - INSET, "{a} isn't inside the corner");
                assert!(step < 0.15 * INSET, "{a} moved {step}");
            }
        }
        // Two segments have only the middle point, which was right.
        assert_eq!(moved > 0, rows > 2, "{rows} segments: {moved} moved");
    }
}

#[test]
fn an_inner_corner_mirrors_the_outer_one() {
    // The same cube seen from inside: every strip bends the other way.
    let m = cube();
    let mut hollow = m.clone();
    for f in hollow.faces.iter_mut() {
        f.vertices.reverse();
    }
    let edges = edges_at(&m, DVec3::ONE);
    let settings = settings(6, false, CornerPattern::Balanced);
    let sorted = |m: &Mesh| {
        let mut at: Vec<[i64; 3]> = m
            .vertices
            .iter()
            .map(|p| p.to_array().map(|x| (x * 1e8).round() as i64))
            .collect();
        at.sort_unstable();
        at
    };
    let (out, inner) = (
        bevel(&m, &edges, &settings),
        bevel(&hollow, &edges, &settings),
    );
    assert_eq!(sorted(&out), sorted(&inner));
}

#[test]
fn depth_zero_leaves_the_corner_flat() {
    let m = cube();
    let edges = edges_at(&m, DVec3::ONE);
    for rows in [3, 4, 5, 6] {
        let mut settings = settings(rows, false, CornerPattern::Balanced);
        settings.depth = 0.;
        let out = bevel(&m, &edges, &settings);
        // The plane through the three strip corners.
        let level = 3. - INSET * 2.;
        let mut inside = out.vertices.to_vec();
        inside.retain(|p| p.min_element() > 1. - INSET - 1e-9 && p.element_sum() < 3. - 1e-9);
        assert!(inside.len() > 3);
        for p in inside {
            assert!((p.element_sum() - level).abs() < 1e-9, "{rows}: {p}");
        }
    }
}

/// A box corner at (1, 1, 1) with the top (y = 1) in one piece, or split by
/// lines from that corner to `far` points on the top's back side. One side
/// leans, so the top's corner isn't square.
fn box_split_to(far: &[DVec3]) -> Mesh {
    // Bottom 0..4, top 4..8; the corner is 6. The z side leans.
    let mut points = vec![
        DVec3::new(-1., -1., -1.),
        DVec3::new(1., -1., -1.),
        DVec3::new(1., -1., 1.),
        DVec3::new(-1., -1., 1.4),
        DVec3::new(-1., 1., -1.),
        DVec3::new(1., 1., -1.),
        DVec3::new(1., 1., 1.),
        DVec3::new(-1., 1., 1.4),
    ];
    // Around the top from the corner: the corner's x neighbor, the far
    // sides with the split points on them, its z neighbor.
    let mut around = vec![5];
    let mut back = vec![5];
    for &p in far {
        points.push(p);
        let id = points.len() as u32 - 1;
        around.push(id);
        back.push(id);
    }
    around.extend([4, 7]);
    let mut polygons = vec![
        vec![0, 1, 2, 3],
        vec![1, 5, 6, 2],
        vec![2, 6, 7, 3],
        vec![3, 7, 4, 0],
    ];
    let mut wall = vec![1, 0, 4];
    wall.extend(back.iter().rev());
    polygons.push(wall);
    // One top polygon per gap between split lines.
    let mut start = 0;
    for end in (1..=far.len()).chain([around.len() - 1]) {
        let mut top = vec![6];
        top.extend(&around[start..=end]);
        polygons.push(top);
        start = end;
    }
    mesh_of(points, polygons)
}

/// The three edges of the box corner, not the split lines.
const BOX_EDGES: [(u32, u32); 3] = [(5, 6), (6, 7), (2, 6)];

fn split_line() -> DVec3 {
    DVec3::new(0.2, 1., -1.)
}

/// EBK-15: an unselected edge that only splits a flat side changes nothing.
#[test]
fn a_split_side_gives_the_same_corner_as_a_whole_one() {
    let (whole, split) = (box_split_to(&[]), box_split_to(&[split_line()]));
    for corner in [CornerPattern::Balanced, CornerPattern::Patch] {
        for rows in 1..=7 {
            let settings = settings(rows, false, corner);
            let a = bevel(&whole, &BOX_EDGES, &settings);
            let b = bevel(&split, &BOX_EDGES, &settings);
            let what = format!("{corner:?}, {rows} segments");
            assert_eq!(b.vertices.len(), a.vertices.len() + 1, "{what}");
            assert_eq!(b.faces.len(), a.faces.len() + 1, "{what}");
            for p in b.vertices.iter() {
                let same = a.vertices.iter().any(|q| p.distance(*q) < 1e-9);
                assert!(same || *p == split_line(), "{what}: {p} is new");
            }
        }
    }
}

/// Where the split line ends at the bevel.
fn split_end(out: &Mesh) -> DVec3 {
    let far = out.vertices.iter().position(|p| *p == split_line());
    let far = far.unwrap() as u32;
    let others = out.edges().into_iter().filter_map(|(a, b)| match far {
        f if f == a => Some(b),
        f if f == b => Some(a),
        _ => None,
    });
    let mut ends: Vec<DVec3> = others.map(|o| out.vertices[o as usize]).collect();
    ends.retain(|p| p.z > 0.);
    assert_eq!(ends.len(), 1, "{ends:?}");
    ends[0]
}

fn on_its_line(p: DVec3) -> bool {
    let line = (split_line() - DVec3::ONE).normalize();
    (p - DVec3::ONE).cross(line).length() < 1e-9 && (p.distance(DVec3::ONE) - INSET).abs() < 1e-9
}

/// The point still slides the Inset along the split line everywhere the
/// unsplit corner wasn't measured, and where only two strips meet (EB-CB-02).
#[test]
fn other_split_corners_stay_as_they_were() {
    let split = box_split_to(&[split_line()]);
    let default = settings(4, false, CornerPattern::Balanced);
    assert!(!on_its_line(split_end(&bevel(
        &split, &BOX_EDGES, &default
    ))));

    let two = bevel(&split, &[(5, 6), (6, 7)], &default);
    assert!(on_its_line(split_end(&two)), "two strips");

    for corner in [CornerPattern::NoMitering, CornerPattern::Pinch] {
        let out = bevel(&split, &BOX_EDGES, &settings(4, false, corner));
        assert!(on_its_line(split_end(&out)), "{corner:?}");
    }

    let mut square = default.clone();
    square.options.shape = EdgeBevelShape::Square;
    let out = bevel(&split, &BOX_EDGES, &square);
    assert!(on_its_line(split_end(&out)), "Square");

    let lines = box_split_to(&[split_line(), DVec3::new(-0.6, 1., -1.)]);
    let out = bevel(&lines, &BOX_EDGES, &default);
    assert!(on_its_line(split_end(&out)), "two split lines");
}

/// The point that leaves the split line takes the UV of where it now lies.
#[test]
fn the_moved_point_keeps_the_uvs_in_place() {
    let mut split = box_split_to(&[split_line()]);
    let flat = |p: DVec3| DVec2::new(p.x, p.z);
    let points = &split.vertices;
    let uvs_of = |f: &Face| {
        let corners = f.vertices.iter();
        corners.map(|&v| Some(flat(points[v as usize]))).collect()
    };
    let uvs: Vec<Vec<Option<DVec2>>> = split.faces.iter().map(uvs_of).collect();
    split.uv_maps.insert("Texture".into(), uvs);
    for chamfer in [false, true] {
        let settings = settings(4, chamfer, CornerPattern::Balanced);
        let out = bevel(&split, &BOX_EDGES, &settings);
        let mut top = 0;
        for (f, uvs) in out.faces.iter().zip(out.uv_maps["Texture"].iter()) {
            let at = |v: &u32| out.vertices[*v as usize];
            if !f.vertices.iter().all(|v| (at(v).y - 1.).abs() < 1e-9) {
                continue;
            }
            top += 1;
            for (v, uv) in f.vertices.iter().zip(uvs) {
                let p = at(v);
                let uv = uv.unwrap_or_else(|| panic!("{p} has no UV, chamfer {chamfer}"));
                assert!(uv.distance(flat(p)) < 1e-9, "{p} has {uv}");
            }
        }
        assert_eq!(top, 2, "the top's two polygons");
    }
}

/// Every new point gets its weight, also on the strips' rows and inside the
/// corner, with the side whole or split.
#[test]
fn the_corner_keeps_the_point_weights() {
    for lines in [&[][..], &[split_line()][..]] {
        let mut m = box_split_to(lines);
        let weights = (0..m.vertices.len() as u32).map(|v| (v, 0.5)).collect();
        m.attributes.point_weights.insert("Weight".into(), weights);
        for chamfer in [false, true] {
            let settings = settings(4, chamfer, CornerPattern::Balanced);
            let out = bevel(&m, &BOX_EDGES, &settings);
            let weights = &out.attributes.point_weights["Weight"];
            let missing: Vec<u32> = (0..out.vertices.len() as u32)
                .filter(|v| weights.get(v).is_none_or(|w| (w - 0.5).abs() > 1e-9))
                .collect();
            assert!(missing.is_empty(), "chamfer {chamfer}: {missing:?}");
        }
    }
}

/// A tester's die: a sunk outline on a flat top, its rim and its upright
/// edges beveled, with an unselected edge from a corner of the rim running
/// out close to one of its sides. The corner's point slid along that edge to
/// the wrong side of the other strip, and the strip folded over itself.
#[test]
fn a_split_outside_a_sunk_corner_folds_no_strip() {
    // The top's rim 0..4, the rim of the hole 4..8, its floor 8..12, bottom
    // 12..16; the lines run from hole corners 7 and 5 to rim points 2 and 0.
    let outer = [[-1., -0.95], [1., -0.95], [1., 0.95], [-1., 0.95]];
    let inner = [[-0.3, -0.3], [0.3, -0.3], [0.3, 0.3], [-0.3, 0.3]];
    let rings = [(outer, 1.), (inner, 1.), (inner, 0.), (outer, -1.)];
    let ring = |(ring, y): ([[f64; 2]; 4], f64)| ring.map(|[x, z]| DVec3::new(x, y, z));
    let points: Vec<DVec3> = rings.into_iter().flat_map(ring).collect();
    let mut polygons = vec![vec![5, 6, 7, 2, 1, 0], vec![7, 4, 5, 0, 3, 2]];
    for k in 0..4 {
        let j = (k + 1) % 4;
        polygons.push(vec![4 + j, 4 + k, 8 + k, 8 + j]);
        polygons.push(vec![k, j, 12 + j, 12 + k]);
    }
    polygons.extend([vec![11, 10, 9, 8], vec![12, 13, 14, 15]]);
    let m = mesh_of(points, polygons);
    m.validate().unwrap();
    let rim = (4..8).map(|k| (k, 4 + (k + 1) % 4));
    let edges: Vec<(u32, u32)> = rim.chain((4..8).map(|k| (k, k + 4))).collect();

    for rows in [1, 2, 4] {
        let mut settings = settings(rows, false, CornerPattern::Balanced);
        settings.width = 0.02;
        let out = bevel(&m, &edges, &settings);
        // A folded strip's long sides cross, seen from above.
        for f in out.faces.iter().filter(|f| f.vertices.len() == 4) {
            let at = |i: usize| {
                let p = out.vertices[f.vertices[i] as usize];
                DVec2::new(p.x, p.z)
            };
            let side = |a: usize, b: usize, c: usize| (at(b) - at(a)).perp_dot(at(c) - at(a));
            let cross = |a, b, c, d| {
                side(a, b, c) * side(a, b, d) < -1e-14 && side(c, d, a) * side(c, d, b) < -1e-14
            };
            let folded = cross(0, 1, 2, 3) || cross(1, 2, 3, 0);
            assert!(!folded, "{rows} segments: {:?} is folded", f.vertices);
        }
    }
}
