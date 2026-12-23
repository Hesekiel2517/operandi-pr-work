use super::*;
use crate::SmoothOptions;
use crate::deform::smooth_geometry;
use std::collections::{BTreeMap, BTreeSet};

/// Quads along each side of the test cube: 386 points in all.
const SIDE: i32 = 8;

fn mesh_of(vertices: Vec<DVec3>, faces: Vec<Vec<u32>>) -> Mesh {
    let faces: Vec<_> = faces
        .into_iter()
        .map(|vertices| crate::Face {
            vertices,
            uv: None,
            material: Default::default(),
            smooth: false,
            part: None,
            material_label: None,
        })
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// A 1 m cube of quads, its corners facing out.
fn cube() -> Mesh {
    let mut index = BTreeMap::new();
    let mut vertices = Vec::new();
    let mut faces = Vec::new();
    for axis in 0..3 {
        for end in [0, SIDE] {
            let mut at = |u: i32, v: i32| {
                let mut key = [0; 3];
                key[axis] = end;
                key[(axis + 1) % 3] = u;
                key[(axis + 2) % 3] = v;
                *index.entry(key).or_insert_with(|| {
                    let p = DVec3::from(key.map(f64::from)) / f64::from(SIDE);
                    vertices.push(p - 0.5);
                    vertices.len() as u32 - 1
                })
            };
            for u in 0..SIDE {
                for v in 0..SIDE {
                    let mut quad = vec![at(u, v), at(u + 1, v), at(u + 1, v + 1), at(u, v + 1)];
                    if end == 0 {
                        quad.reverse();
                    }
                    faces.push(quad);
                }
            }
        }
    }
    mesh_of(vertices, faces)
}

fn sphere() -> Mesh {
    let mut mesh = cube();
    for p in &mut mesh.vertices {
        *p = p.normalize() * 0.5;
    }
    mesh
}

/// A 1 m sheet of 10 × 10 quads, `height` high at each point.
fn sheet(height: impl Fn(usize, usize) -> f64) -> Mesh {
    let n = 11;
    let vertices = (0..n * n)
        .map(|v| {
            DVec3::new(
                (v % n) as f64 * 0.1,
                height(v % n, v / n),
                (v / n) as f64 * 0.1,
            )
        })
        .collect();
    let faces = (0..(n - 1) * (n - 1))
        .map(|f| {
            let a = (f / (n - 1) * n + f % (n - 1)) as u32;
            let n = n as u32;
            vec![a, a + n, a + n + 1, a + 1]
        })
        .collect();
    mesh_of(vertices, faces)
}

fn all(mesh: &Mesh) -> BTreeSet<u32> {
    (0..mesh.vertices.len() as u32).collect()
}

fn preserved(
    mesh: &Mesh,
    points: &BTreeSet<u32>,
    iterations: u32,
    weights: Option<&[f64]>,
) -> Mesh {
    let options = SmoothOptions {
        iterations,
        preserve_volume: true,
        ..Default::default()
    };
    smooth_geometry(mesh, points, &options, weights).unwrap()
}

fn volume(mesh: &Mesh) -> f64 {
    let at = |v: u32| mesh.vertices[v as usize];
    mesh.faces
        .iter()
        .map(|f| {
            let v = &f.vertices;
            let six = |a, b, c| at(a).dot(at(b).cross(at(c)));
            (six(v[0], v[1], v[3]) + six(v[1], v[2], v[3])) / 6.
        })
        .sum()
}

fn average_edge(mesh: &Mesh) -> f64 {
    let edges = mesh.edges();
    let length =
        |&(a, b): &(u32, u32)| mesh.vertices[a as usize].distance(mesh.vertices[b as usize]);
    edges.iter().map(length).sum::<f64>() / edges.len() as f64
}

/// The change of `measure` in percent.
fn change(measure: fn(&Mesh) -> f64, before: &Mesh, after: &Mesh) -> f64 {
    (measure(after) / measure(before) - 1.) * 100.
}

/// The measured sphere. At 20 iterations the reference leaves a few points
/// uncorrected (SPV-10) and ours doesn't, hence the wider margin.
#[test]
fn a_sphere_changes_by_the_measured_amounts() {
    let mesh = sphere();
    for (iterations, volumes, edges, margin) in [
        (1, -0.013, -0.07, 0.0006),
        (5, -0.053, -0.23, 0.0006),
        (20, -0.129, -0.46, 0.003),
    ] {
        let out = preserved(&mesh, &all(&mesh), iterations, None);
        let (v, e) = (
            change(volume, &mesh, &out),
            change(average_edge, &mesh, &out),
        );
        assert!((v - volumes).abs() < margin, "{iterations}: volume {v}");
        assert!((e - edges).abs() < 0.006, "{iterations}: edge {e}");
    }
}

/// A cube stays a cube, also far from the origin. Past ten iterations its
/// points may slide a little inside their sides, not off them.
#[test]
fn a_cube_keeps_its_shape() {
    for away in [0., 100.] {
        let mut mesh = cube();
        for p in &mut mesh.vertices {
            *p += DVec3::splat(away);
        }
        let out = preserved(&mesh, &all(&mesh), 10, None);
        for (a, b) in mesh.vertices.iter().zip(&out.vertices) {
            assert!(a.distance(*b) < 1e-9, "{a} went to {b}");
        }
        let out = preserved(&mesh, &all(&mesh), 20, None);
        for p in &out.vertices {
            let side = (*p - away).abs().max_element();
            assert!((side - 0.5).abs() < 1e-9, "{p} left the cube");
        }
        let edge = change(average_edge, &mesh, &out);
        assert!(edge.abs() < 0.005, "edges changed by {edge} %");
    }
}

/// SPV-04: after the tenth iteration only the last one is corrected.
#[test]
fn the_first_ten_iterations_and_the_last_are_corrected() {
    let corrected = |iterations| -> Vec<u32> {
        (0..iterations)
            .filter(|&i| StartSurface::corrects_after(i, iterations))
            .collect()
    };
    assert_eq!(corrected(3), [0, 1, 2]);
    assert_eq!(corrected(13), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12]);
}

/// SPV-02, SPV-03: a raised point slides back up its own normal, which leans
/// a hair, to the top of its bump. So the bump stays.
#[test]
fn a_bump_goes_back_onto_the_start_surface() {
    let mesh = sheet(|x, z| if (x, z) == (5, 5) { 0.02 } else { 0. });
    let middle = 5 * 11 + 5;
    let plain = smooth_geometry(&mesh, &all(&mesh), &SmoothOptions::default(), None).unwrap();
    assert!(plain.vertices[middle].y < 0.016);
    let out = preserved(&mesh, &all(&mesh), 1, None);
    assert!(out.vertices[middle].distance(mesh.vertices[middle]) < 1e-5);
}

/// SPV-05: a border point pushed off the sheet has no surface on its line,
/// so it stays where smoothing put it.
#[test]
fn a_line_that_misses_leaves_the_point_smoothed() {
    let mesh = sheet(|_, _| 0.);
    let surface = StartSurface::new(&mesh, &[0]).unwrap();
    let mut points = mesh.vertices.clone();
    let off = DVec3::new(-0.01, 0.03, -0.01);
    points[0] = off;
    surface.correct(&mut points);
    assert_eq!(points[0], off);
    // Over the sheet it comes down.
    points[0] = DVec3::new(0.01, 0.03, 0.01);
    surface.correct(&mut points);
    assert!(points[0].distance(DVec3::new(0.01, 0., 0.01)) < 1e-9);
}

/// SPV-06: what isn't selected stays put.
#[test]
fn points_that_are_not_selected_stay() {
    let mesh = sheet(|x, z| ((x * 7 + z * 3) % 5) as f64 * 0.01);
    let points: BTreeSet<u32> = (40..60).collect();
    let out = preserved(&mesh, &points, 5, None);
    for v in 0..mesh.vertices.len() {
        assert!(points.contains(&(v as u32)) || out.vertices[v] == mesh.vertices[v]);
    }
    assert_ne!(out.vertices, mesh.vertices);
}

/// SPV-07: a falloff blends once, after the corrections.
#[test]
fn a_falloff_blends_the_corrected_result() {
    let mesh = sheet(|x, z| ((x * 7 + z * 3) % 5) as f64 * 0.01);
    let full = preserved(&mesh, &all(&mesh), 5, None);
    let half = preserved(&mesh, &all(&mesh), 5, Some(&vec![0.5; mesh.vertices.len()]));
    for v in 0..mesh.vertices.len() {
        let middle = mesh.vertices[v].lerp(full.vertices[v], 0.5);
        assert!(half.vertices[v].distance(middle) < 1e-12);
    }
}
