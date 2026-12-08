//! Edge Slide's Stop Negative Slide ("Stop at Edges"), ESS-01..04: both
//! signs slide; Percent is limited to ±100 %, Distance to the shortest rail
//! across the whole selection. The cases are the spec's ESS-C01..C15
//! (positive = toward lower X in every fixture).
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

/// A grid flat in Y = 0: row `r` sits at z = r with its points at `rows[r]`
/// xs; quads row by row.
fn grid(rows: &[&[f64]]) -> Mesh {
    let cols = rows[0].len() as u32;
    let vertices = rows
        .iter()
        .enumerate()
        .flat_map(|(z, xs)| xs.iter().map(move |&x| DVec3::new(x, 0., z as f64)))
        .collect();
    let mut faces = Vec::new();
    for r in 0..rows.len() as u32 - 1 {
        for c in 0..cols - 1 {
            let v = r * cols + c;
            faces.push(face(&[v, v + 1, v + cols + 1, v + cols]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// The edges of column `c` in a grid with `cols` points a row.
fn column(c: u32, cols: u32, rows: u32) -> Vec<(u32, u32)> {
    (0..rows - 1)
        .map(|r| (r * cols + c, (r + 1) * cols + c))
        .collect()
}

/// G-flat: x 0..4 for z 0..2, the x = 2 column selected.
fn g_flat() -> (Mesh, Vec<(u32, u32)>) {
    let row: &[f64] = &[0., 1., 2., 3., 4.];
    (grid(&[row, row, row]), column(2, 5, 3))
}

/// G-uneven: the x-index 2 column (x 2, 2, 2.2) selected.
fn g_uneven() -> (Mesh, Vec<(u32, u32)>) {
    let m = grid(&[
        &[0., 1., 2., 3., 4.],
        &[0., 0.5, 2., 3.6, 4.],
        &[0., 1.5, 2.2, 3., 4.],
    ]);
    (m, column(2, 5, 3))
}

/// G-strip: one row of quads, the x = 1 and x = 4 columns selected (two
/// separate edges).
fn g_strip() -> (Mesh, Vec<(u32, u32)>) {
    let row: &[f64] = &[0., 1., 2., 2.5, 4., 5., 6.5];
    (grid(&[row, row]), vec![(1, 8), (4, 11)])
}

fn stop() -> SlideExtras {
    SlideExtras {
        stop_negative: true,
        ..Default::default()
    }
}

fn slide(
    (mesh, edges): (Mesh, Vec<(u32, u32)>),
    amount: f64,
    by_distance: bool,
    extras: &SlideExtras,
) -> Mesh {
    edge_slide_extra(&mesh, &edges, amount, by_distance, None, extras)
        .unwrap()
        .0
}

fn has_point(m: &Mesh, x: f64, z: f64) -> bool {
    m.vertices
        .iter()
        .any(|p| p.distance(DVec3::new(x, 0., z)) < 1e-9)
}

/// The x of each listed point (unmerged slides keep their numbering).
fn xs(m: &Mesh, points: &[usize]) -> Vec<f64> {
    points.iter().map(|&v| m.vertices[v].x).collect()
}

fn assert_xs(m: &Mesh, points: &[usize], want: &[f64]) {
    let got = xs(m, points);
    assert!(
        got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9),
        "got {got:?}, want {want:?}"
    );
}

const FLAT_COLUMN: [usize; 3] = [2, 7, 12];
const STRIP_COLUMNS: [usize; 2] = [1, 4];

#[test]
fn ess_c01_negative_percent_slides_with_stop() {
    let m = slide(g_flat(), -0.5, false, &stop());
    assert_eq!(m.vertices.len(), 15);
    assert_xs(&m, &FLAT_COLUMN, &[2.5; 3]);
}

#[test]
fn ess_c02_c03_percent_past_100_merges_into_the_neighbour() {
    let m = slide(g_flat(), -1.5, false, &stop());
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 6));
    assert!((0..3).all(|z| has_point(&m, 3., z as f64) && !has_point(&m, 2., z as f64)));
    let m = slide(g_flat(), 1.5, false, &stop());
    assert_eq!(m.vertices.len(), 12);
    assert!((0..3).all(|z| has_point(&m, 1., z as f64) && !has_point(&m, 2., z as f64)));
}

#[test]
fn ess_c04_c05_stop_off_overshoots() {
    let m = slide(g_flat(), 1.5, false, &SlideExtras::default());
    assert_eq!(m.vertices.len(), 15);
    assert_xs(&m, &FLAT_COLUMN, &[0.5; 3]);
    let m = slide(g_flat(), -1.5, false, &SlideExtras::default());
    assert_eq!(m.vertices.len(), 15);
    assert_xs(&m, &FLAT_COLUMN, &[3.5; 3]);
}

#[test]
fn ess_c06_c07_uneven_rails() {
    let m = slide(g_uneven(), -0.5, false, &stop());
    assert_xs(&m, &FLAT_COLUMN, &[2.5, 2.8, 2.6]);
    let m = slide(g_uneven(), -0.5, true, &stop());
    assert_xs(&m, &FLAT_COLUMN, &[2.5, 2.5, 2.7]);
}

#[test]
fn ess_c08_c09_distance_stops_at_the_shortest_rail() {
    // -2 is limited to 0.8 (row z2's rail); that row merges into 3.0.
    let m = slide(g_uneven(), -2., true, &stop());
    assert_eq!(m.vertices.len(), 14);
    assert!(has_point(&m, 2.8, 0.) && has_point(&m, 2.8, 1.) && has_point(&m, 3., 2.));
    assert!(!has_point(&m, 2.2, 2.));
    // 2 is limited to 0.7; row z2 merges into 1.5.
    let m = slide(g_uneven(), 2., true, &stop());
    assert_eq!(m.vertices.len(), 14);
    assert!(has_point(&m, 1.3, 0.) && has_point(&m, 1.3, 1.) && has_point(&m, 1.5, 2.));
    assert!(!has_point(&m, 2.2, 2.));
}

#[test]
fn ess_c10_percent_far_past_merges_the_whole_column() {
    for (amount, x) in [(3., [1., 0.5, 1.5]), (-3., [3., 3.6, 3.])] {
        let m = slide(g_uneven(), amount, false, &stop());
        assert_eq!(m.vertices.len(), 12, "{amount}");
        assert!(
            x.iter()
                .enumerate()
                .all(|(z, &x)| has_point(&m, x, z as f64))
        );
    }
}

#[test]
fn ess_c11_c15_separate_groups() {
    let m = slide(g_strip(), 0.8, true, &stop());
    assert_xs(&m, &STRIP_COLUMNS, &[0.2, 3.2]);
    let m = slide(g_strip(), -0.5, false, &stop());
    assert_xs(&m, &STRIP_COLUMNS, &[1.5, 4.5]);
}

#[test]
fn ess_c12_c13_distance_limit_spans_the_whole_selection() {
    // Limited to 1.0, the x = 1 column's rail: it merges into 0 and the
    // other column lands at 3.0.
    let m = slide(g_strip(), 1.2, true, &stop());
    assert_eq!(m.vertices.len(), 12);
    assert!(has_point(&m, 3., 0.) && has_point(&m, 3., 1.));
    assert!(!has_point(&m, 1., 0.) && !has_point(&m, 4., 0.));
    // Both rails toward +X are 1.0: both merge.
    let m = slide(g_strip(), -1.2, true, &stop());
    assert_eq!(m.vertices.len(), 10);
    assert!(!has_point(&m, 1., 0.) && !has_point(&m, 4., 0.));
}

#[test]
fn ess_c14_stop_off_distance_is_not_limited() {
    let m = slide(g_strip(), 1.2, true, &SlideExtras::default());
    assert_eq!(m.vertices.len(), 14);
    assert_xs(&m, &STRIP_COLUMNS, &[-0.2, 2.8]);
}

#[test]
fn ess_q1_falloff_weights_apply_after_the_limit() {
    // Provisional: -2 is limited to 0.8 first, then every point takes half.
    let (mesh, edges) = g_uneven();
    let weights = vec![0.5; mesh.vertices.len()];
    let (m, _) = edge_slide_extra(&mesh, &edges, -2., true, Some(&weights), &stop()).unwrap();
    assert_eq!(m.vertices.len(), 15);
    assert_xs(&m, &FLAT_COLUMN, &[2.4, 2.4, 2.6]);
}

#[test]
fn ess_q2_linear_takes_the_same_limit() {
    // Provisional: Linear toward +X with Distance 2 stops at 0.8, and
    // Linear never merges (SL-04).
    let linear = SlideExtras {
        linear: true,
        direction: DVec3::X,
        ..stop()
    };
    let m = slide(g_uneven(), 2., true, &linear);
    assert_eq!(m.vertices.len(), 15);
    assert_xs(&m, &FLAT_COLUMN, &[2.8, 2.8, 3.]);
}
