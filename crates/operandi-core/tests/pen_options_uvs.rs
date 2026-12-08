//! Pen Project To, Distance and Align/Orient/Local/Corner (spec
//! pen-curves-2026-12-02, PC-10, PC-12, PC-13).
use glam::{DVec2, DVec3};
use operandi_core::*;

fn d(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.)
}

/// The test line: one unit along X, a diagonal, one unit along X.
const LINE: [DVec3; 4] = [
    DVec3::new(0., 0., 0.),
    DVec3::new(1., 0., 0.),
    DVec3::new(2., 1., 0.),
    DVec3::new(3., 1., 0.),
];

fn options(f: impl FnOnce(&mut PenOptions)) -> PenOptions {
    let mut o = PenOptions {
        plane_normal: DVec3::Z,
        make_uvs: true,
        ..Default::default()
    };
    f(&mut o);
    o
}

fn wall(offset: f64, project: PenProject) -> PenOptions {
    options(|o| {
        o.wall = WallMode::BothSides;
        o.offset = offset;
        o.project = project;
    })
}

/// Each point's Texture UV (every corner of a point agrees here).
fn point_uvs(m: &Mesh) -> Vec<DVec2> {
    let rows = &m.uv_maps["Texture"];
    let mut uvs = vec![DVec2::NAN; m.vertices.len()];
    for (f, row) in m.faces.iter().zip(rows) {
        for (&v, uv) in f.vertices.iter().zip(row) {
            let uv = uv.unwrap();
            assert!(uvs[v as usize].is_nan() || uvs[v as usize] == uv);
            uvs[v as usize] = uv;
        }
    }
    uvs
}

fn near(a: DVec2, b: DVec2) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn defaults_follow_the_reference() {
    let o = PenOptions::default();
    assert_eq!(o.project, PenProject::Backdrop);
    assert_eq!(o.distance, 0.);
    assert!(o.straight_line_snap && o.world_axis_snap && o.right_angle_snap);
    assert!(o.align && !o.orient && !o.local && !o.corner);
    assert!(!o.make_uvs);
}

#[test]
fn planar_uvs_divide_by_the_larger_extent_with_no_offset() {
    let rect = [d(0., 0.), d(2., 0.), d(2., 1.), d(0., 1.)];
    for project in [
        PenProject::Backdrop,
        PenProject::ActionAxis,
        PenProject::UvDirection,
    ] {
        let m = pen_geometry(&rect, &options(|o| o.project = project)).unwrap();
        for (p, uv) in m.vertices.iter().zip(point_uvs(&m)) {
            assert!(
                near(uv, DVec2::new(p.x / 2., p.y / 2.)),
                "{project:?} {p}: {uv}"
            );
        }
    }
    // Make UVs off writes no map.
    let m = pen_geometry(&rect, &options(|o| o.make_uvs = false)).unwrap();
    assert!(!m.uv_maps.contains_key("Texture"));
}

#[test]
fn a_planar_wall_is_scaled_by_its_drawn_line() {
    // The line is 3 × 1, the wall a little wider: the scale is 3.
    for project in [PenProject::Backdrop, PenProject::ActionAxis] {
        let m = pen_geometry(&LINE, &wall(0.1, project)).unwrap();
        for (p, uv) in m.vertices.iter().zip(point_uvs(&m)) {
            assert!(near(uv, DVec2::new(p.x / 3., p.y / 3.)), "{p}: {uv}");
        }
    }
}

#[test]
fn uv_direction_runs_along_and_across_a_wall() {
    let total = 2. + 2f64.sqrt();
    let along = [0., 1. / total, (1. + 2f64.sqrt()) / total, 1.];
    for offset in [0.1, 0.3] {
        let m = pen_geometry(&LINE, &wall(offset, PenProject::UvDirection)).unwrap();
        let uvs = point_uvs(&m);
        // Points come in (left, right) pairs per line point.
        for (i, u) in along.iter().enumerate() {
            assert!(
                near(uvs[2 * i], DVec2::new(*u, 1. / 3.)),
                "{i}: {}",
                uvs[2 * i]
            );
            assert!(
                near(uvs[2 * i + 1], DVec2::new(*u, 0.)),
                "{i}: {}",
                uvs[2 * i + 1]
            );
        }
    }
}

#[test]
fn typed_points_ignore_distance_snaps_and_the_frame_options() {
    let base = pen_geometry(&LINE, &wall(0.1, PenProject::Backdrop)).unwrap();
    let changes: [fn(&mut PenOptions); 6] = [
        |o| o.distance = 2.,
        |o| o.align = false,
        |o| o.orient = true,
        |o| o.local = true,
        |o| o.corner = true,
        |o| {
            o.straight_line_snap = false;
            o.world_axis_snap = false;
            o.right_angle_snap = false;
        },
    ];
    for change in changes {
        let mut o = wall(0.1, PenProject::Backdrop);
        change(&mut o);
        let m = pen_geometry(&LINE, &o).unwrap();
        assert_eq!(m.vertices, base.vertices);
        assert_eq!(m.faces, base.faces);
    }
    // The wall's corners stay mitred.
    let corner = base.vertices[2];
    assert!((corner - d(1. - (std::f64::consts::FRAC_PI_8).tan() * 0.1, 0.1)).length() < 1e-9);
}

/// The measured Pen cases' points, polygons and UVs (up to a polygon's
/// starting corner), to 1e-4 (spec pen-curves-2026-12-02).
#[cfg(operandi_specs)]
#[test]
fn pc_pen_cases_match() {
    use serde_json::Value;
    let path = std::path::Path::new(env!("OPERANDI_SPECS_DIR"))
        .join("specifications/pen-curves-2026-12-02/cases.json");
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    // Measured cases with nothing the numeric route builds differently:
    // Make Quads with six typed points is a quirk the spec says not to
    // copy (PC-11).
    let skip = ["PC-pen-quads-6"];
    let v3 = |v: &Value| {
        let a = v.as_array().unwrap();
        DVec3::new(
            a[0].as_f64().unwrap(),
            a[1].as_f64().unwrap(),
            a[2].as_f64().unwrap(),
        )
    };
    for (id, case) in all["cases"].as_object().unwrap() {
        if case["tool"] != "prim.pen" || skip.contains(&id.as_str()) {
            continue;
        }
        let typed: Vec<DVec3> = case["typed_points"]
            .as_array()
            .unwrap()
            .iter()
            .map(v3)
            .collect();
        let opts = &case["options"];
        let o = options(|o| {
            o.make_uvs = opts["uvs"] == 1;
            o.close = opts["close"] == 1;
            // The reference's Type order: Polygon, Vertices, Spline
            // Patch, Subdivision, Polyline, Catmull-Clark, B-Spline.
            o.output = match opts["type"].as_i64() {
                Some(4) => PenType::Polyline,
                Some(6) => PenType::BSpline,
                _ => PenType::Polygon,
            };
            if let Some(w) = opts["wall"].as_i64().filter(|w| *w != 0) {
                o.wall = match w {
                    1 => WallMode::Inner,
                    2 => WallMode::Outer,
                    _ => WallMode::BothSides,
                };
                o.offset = opts["offset"].as_f64().unwrap();
            }
            o.project = match opts["proj"].as_i64() {
                Some(1) => PenProject::ActionAxis,
                Some(2) => PenProject::UvDirection,
                _ => PenProject::Backdrop,
            };
            o.distance = opts["dist"].as_f64().unwrap_or(0.);
        });
        let m = pen_geometry(&typed, &o).unwrap();
        let out = &case["output"];
        let want: Vec<DVec3> = out["points"].as_array().unwrap().iter().map(v3).collect();
        assert_eq!(m.vertices.len(), want.len(), "{id}");
        for (g, w) in m.vertices.iter().zip(&want) {
            assert!(g.distance(*w) < 1e-4, "{id}: {g} vs {w}");
        }
        let polygons = out["polygons"].as_array().unwrap();
        if polygons.is_empty() {
            // PC-pen-dist-set2: two typed points; only where they land is
            // measured (Distance leaves them alone).
            continue;
        }
        assert_eq!(m.faces.len(), polygons.len(), "{id}");
        let uvs = out["uv"].as_array().filter(|_| opts["uvs"] == 1);
        for (k, (f, wp)) in m.faces.iter().zip(polygons).enumerate() {
            let mut wp: Vec<u32> = wp
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_u64().unwrap() as u32)
                .collect();
            // A closed line repeats its first point at the end there;
            // Operandi keeps a closed flag instead (PC-02).
            if wp.len() > 1 && wp.first() == wp.last() {
                wp.pop();
            }
            let shift = (0..wp.len())
                .find(|&s| (0..wp.len()).all(|j| f.vertices[(j + s) % wp.len()] == wp[j]))
                .unwrap_or_else(|| panic!("{id}: polygon {k} {:?} vs {wp:?}", f.vertices));
            if let Some(rows) = uvs.filter(|r| !r.is_empty()) {
                let got = &m.uv_maps["Texture"][k];
                for (j, w) in rows[k].as_array().unwrap().iter().enumerate() {
                    let w = DVec2::new(w[0].as_f64().unwrap(), w[1].as_f64().unwrap());
                    let g = got[(j + shift) % wp.len()].unwrap();
                    assert!(
                        g.distance(w) < 1e-4,
                        "{id}: polygon {k} corner {j}: {g} vs {w}"
                    );
                }
            }
        }
    }
}
