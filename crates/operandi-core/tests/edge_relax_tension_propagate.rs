//! Edge Relax Tension, Depth and Propagate (spec pen-curves-2026-12-02,
//! ER-10 and ER-11).
use glam::DVec3;
use operandi_core::edge_relax::{EdgeRelaxOptions, PropagateShape, PropagateSide, edge_relax_with};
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

/// A `w` × `h` quad grid facing +Z; point (x, y) is `y * (w + 1) + x`,
/// moved by `bump`.
fn grid(w: u32, h: u32, bump: impl Fn(u32, u32) -> DVec3) -> Mesh {
    let mut vertices = Vec::new();
    for y in 0..=h {
        for x in 0..=w {
            vertices.push(DVec3::new(x as f64, y as f64, 0.) + bump(x, y));
        }
    }
    let mut faces = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let v = (w + 1) * y + x;
            faces.push(face(&[v, v + 1, v + w + 2, v + w + 1]));
        }
    }
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

fn row_edges(w: u32, y: u32) -> Vec<(u32, u32)> {
    (0..w)
        .map(|x| (y * (w + 1) + x, y * (w + 1) + x + 1))
        .collect()
}

fn at(m: &Mesh, w: u32, x: u32, y: u32) -> DVec3 {
    m.vertices[(y * (w + 1) + x) as usize]
}

fn options(f: impl FnOnce(&mut EdgeRelaxOptions)) -> EdgeRelaxOptions {
    let mut o = EdgeRelaxOptions::default();
    f(&mut o);
    o
}

/// A 6 × 4 grid: row 2 zig-zags ±0.3, rows 1 and 3 are bumped at columns 2
/// (+0.2) and 4 (−0.2); rows 0 and 4 are straight borders.
fn bumpy() -> Mesh {
    grid(6, 4, |x, y| {
        let up = match (y, x) {
            (2, 1 | 3 | 5) => 0.3,
            (2, 2 | 4) => -0.3,
            (1 | 3, 2) => 0.2,
            (1 | 3, 4) => -0.2,
            _ => 0.,
        };
        DVec3::Y * up
    })
}

/// A 6 × 2 grid whose middle row (row 1) zig-zags evenly, so its two
/// end angles match: points 1, 3 and 5 up 0.3, points 2 and 4 down 0.3.
fn even_zig_zag() -> Mesh {
    grid(6, 2, |x, y| {
        DVec3::Y
            * match (y, x) {
                (1, 1 | 3 | 5) => 0.3,
                (1, 2 | 4) => -0.3,
                _ => 0.,
            }
    })
}

/// How far point 3 of `even_zig_zag`'s chain ends up above the chord
/// through points 1 and 5 (y 1.3).
fn middle_bulge(o: &EdgeRelaxOptions) -> f64 {
    let m = even_zig_zag();
    let out = edge_relax_with(&m, &row_edges(6, 1), 0., o).unwrap();
    at(&out, 6, 3, 1).y - 1.3
}

#[test]
fn equal_end_angles_give_an_exact_circular_arc() {
    // ER-10: handles of chord × T / cos²(θ/2) put the middle exactly on
    // the arc that leaves both ends along their end edges.
    let theta = 0.3f64.atan();
    // The chord from point 1 to point 5 is 4 long.
    let sagitta = 2. * (theta / 2.).tan();
    let bulge = middle_bulge(&EdgeRelaxOptions::default());
    assert!((bulge - sagitta).abs() < 1e-9, "{bulge} vs {sagitta}");
}

#[test]
fn tension_and_depth_scale_the_bulge_linearly() {
    let full = middle_bulge(&EdgeRelaxOptions::default());
    for half in [
        options(|o| o.tension = 0.5),
        options(|o| o.depth = 0.5),
        options(|o| {
            o.tension = 2.;
            o.depth = 0.25;
        }),
    ] {
        assert!((middle_bulge(&half) - full / 2.).abs() < 1e-9);
    }
    // Over 100 % and below 0 are allowed.
    assert!((middle_bulge(&options(|o| o.tension = 1.5)) - full * 1.5).abs() < 1e-9);
    assert!((middle_bulge(&options(|o| o.tension = -0.5)) + full / 2.).abs() < 1e-9);
}

#[test]
fn zero_tension_lays_the_inner_points_on_the_chord_bunched_to_the_ends() {
    let m = even_zig_zag();
    let out = edge_relax_with(&m, &row_edges(6, 1), 0., &options(|o| o.tension = 0.)).unwrap();
    // The middle stays over the chord's middle; the others slide toward
    // the chord's ends (the Hermite ease), all at the chord's height.
    assert!((at(&out, 6, 3, 1) - DVec3::new(3., 1.3, 0.)).length() < 1e-9);
    let left = at(&out, 6, 2, 1);
    assert!((left.y - 1.3).abs() < 1e-9 && left.x < 2., "{left}");
    // The four fixed points and the other rows don't move.
    for x in [0, 1, 5, 6] {
        assert_eq!(at(&out, 6, x, 1), at(&m, 6, x, 1));
    }
}

#[test]
fn propagate_zero_leaves_the_neighbouring_rows_alone() {
    let m = bumpy();
    let out = edge_relax_with(&m, &row_edges(6, 2), 0., &Default::default()).unwrap();
    for y in [0, 1, 3, 4] {
        for x in 0..=6 {
            assert_eq!(at(&out, 6, x, y), at(&m, 6, x, y));
        }
    }
}

#[test]
fn propagate_relaxes_each_neighbouring_row_as_its_own_chain() {
    let m = bumpy();
    let edges = row_edges(6, 2);
    let out = edge_relax_with(&m, &edges, 0., &options(|o| o.propagate = 1)).unwrap();
    // Rows 1 and 3 have straight end edges: they flatten back onto y 1, 3.
    for y in [1, 3] {
        for x in 0..=6 {
            let p = at(&out, 6, x, y);
            assert!(
                (p - DVec3::new(x as f64, y as f64, 0.)).length() < 1e-9,
                "{x},{y}: {p}"
            );
        }
    }
    // The same as relaxing that row on its own (here at Tension 50 %).
    let half = options(|o| {
        o.propagate = 1;
        o.tension = 0.5;
    });
    let both = edge_relax_with(&m, &edges, 0., &half).unwrap();
    let alone = edge_relax_with(&m, &row_edges(6, 1), 0., &options(|o| o.tension = 0.5)).unwrap();
    for x in 0..=6 {
        assert!((at(&both, 6, x, 1) - at(&alone, 6, x, 1)).length() < 1e-12);
    }
    // Rows 0 and 4 are borders: Propagate 2 changes nothing more there.
    let two = edge_relax_with(&m, &edges, 0., &options(|o| o.propagate = 2)).unwrap();
    assert_eq!(two.vertices, out.vertices);
    assert_eq!(out.faces.len(), m.faces.len());
}

#[test]
fn propagate_side_picks_the_right_or_left_hand_rows() {
    let m = bumpy();
    let edges = row_edges(6, 2);
    let moved = |side| {
        let o = options(|o| {
            o.propagate = 2;
            o.side = side;
        });
        let out = edge_relax_with(&m, &edges, 0., &o).unwrap();
        [1, 3].map(|y| at(&out, 6, 2, y) != at(&m, 6, 2, y))
    };
    // The chain runs +X on a +Z grid: positive is its right-hand side (−Y).
    assert_eq!(moved(PropagateSide::Positive), [true, false]);
    assert_eq!(moved(PropagateSide::Negative), [false, true]);
    assert_eq!(moved(PropagateSide::Both), [true, true]);
}

#[test]
fn propagate_scale_weakens_the_rows_past_the_first() {
    // An 8-row grid: the chain is row 4, and every row's column 3 is
    // bumped, so both rows on each side have something to relax.
    let m = grid(6, 8, |x, y| {
        DVec3::Y * if x == 3 && y != 0 && y != 8 { 0.2 } else { 0. }
    });
    let edges = row_edges(6, 4);
    let run = |scale, shape| {
        let o = options(|o| {
            o.propagate = 2;
            o.propagate_scale = scale;
            o.shape = shape;
        });
        edge_relax_with(&m, &edges, 0., &o).unwrap()
    };
    for shape in [PropagateShape::Smooth, PropagateShape::Linear] {
        let full = run(1., shape);
        let half = run(0.5, shape);
        for y in [3, 5] {
            // The first row on each side is always relaxed fully.
            assert_eq!(at(&half, 6, 3, y), at(&full, 6, 3, y));
        }
        for y in [2, 6] {
            // The last row goes half way.
            let (from, to) = (at(&m, 6, 3, y), at(&full, 6, 3, y));
            assert!((at(&half, 6, 3, y) - (from + (to - from) * 0.5)).length() < 1e-12);
        }
    }
}

#[test]
fn the_tool_and_mesh_stack_read_the_options() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = bumpy().into();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = row_edges(6, 2).into();
    e.synchronize_identities().unwrap();
    e.dispatch(Command::Activate(Tool::EdgeRelax)).unwrap();
    let mut params = e.session.live.as_ref().unwrap().params.clone();
    params.edge_relax.propagate = 1;
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let after = e.scene.active().unwrap().mesh.to_owned_value();
    assert!((at(&after, 6, 2, 1).y - 1.).abs() < 1e-9);
    assert!((at(&after, 6, 2, 3).y - 3.).abs() < 1e-9);
}

#[test]
fn non_finite_options_are_refused() {
    let m = bumpy();
    let bad = options(|o| o.tension = f64::NAN);
    assert!(edge_relax_with(&m, &row_edges(6, 2), 0., &bad).is_err());
}

/// The measured cases, to 1e-4 (spec pen-curves-2026-12-02).
#[cfg(operandi_specs)]
#[test]
fn erx3_cases_match() {
    use serde_json::Value;
    let path = std::path::Path::new(env!("OPERANDI_SPECS_DIR"))
        .join("specifications/pen-curves-2026-12-02/edge-relax-propagate-cases.json");
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let point = |v: &Value| {
        let a = v.as_array().unwrap();
        DVec3::new(
            a[0].as_f64().unwrap(),
            a[1].as_f64().unwrap(),
            a[2].as_f64().unwrap(),
        )
    };
    for (id, case) in all.as_object().unwrap() {
        let mut o = EdgeRelaxOptions::default();
        for opt in case["options"].as_array().unwrap() {
            let (name, v) = (opt[0].as_str().unwrap(), &opt[1]);
            match name {
                "propagate" => o.propagate = v.as_u64().unwrap() as u32,
                "propscale" => o.propagate_scale = v.as_f64().unwrap(),
                "tension" => o.tension = v.as_f64().unwrap(),
                "propside" => {
                    o.side = match v.as_str().unwrap() {
                        "positive" => PropagateSide::Positive,
                        "negative" => PropagateSide::Negative,
                        _ => PropagateSide::Both,
                    }
                }
                "shape" => {
                    o.shape = match v.as_str().unwrap() {
                        "linear" => PropagateShape::Linear,
                        _ => PropagateShape::Smooth,
                    }
                }
                other => panic!("{id}: unknown option {other}"),
            }
        }
        let input = &case["input"];
        let mesh = Mesh {
            vertices: input["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(point)
                .collect(),
            faces: input["polygons"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let v: Vec<u32> = p
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|i| i.as_u64().unwrap() as u32)
                        .collect();
                    face(&v)
                })
                .collect::<Vec<_>>()
                .into(),
            ..Default::default()
        };
        let edges: Vec<(u32, u32)> = case["selected_edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e[0].as_u64().unwrap() as u32, e[1].as_u64().unwrap() as u32))
            .collect();
        let out = edge_relax_with(&mesh, &edges, 0., &o).unwrap();
        for (i, want) in case["output"]["points"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            let got = out.vertices[i];
            assert!((got - point(want)).length() < 1e-4, "{id} point {i}: {got}");
        }
    }
}
