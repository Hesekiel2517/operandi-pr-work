//! Primitive options from parity batch 4 (spec transform-parity-2026-12-03,
//! PR-01..PR-06): Torus and Capsule Min/Max, UV Gaps, UV Distortion
//! Compensation, Cube Patch, Cylinder Bulge and Flip Plane.
use glam::{DVec2, DVec3};
use operandi_core::*;

const EPS: f64 = 1e-9;

fn texture(mesh: &Mesh) -> Vec<DVec2> {
    mesh.uv_maps[PRIMITIVE_UV_MAP]
        .iter()
        .flatten()
        .map(|uv| uv.expect("every corner has a UV"))
        .collect()
}

fn with_common(common: PrimitiveCommon) -> (CubeShape, SphereShape, CylinderShape) {
    (
        CubeShape {
            common,
            ..Default::default()
        },
        SphereShape {
            common,
            ..Default::default()
        },
        CylinderShape {
            common,
            ..Default::default()
        },
    )
}

fn gaps(percent: f64) -> PrimitiveCommon {
    PrimitiveCommon {
        uv_gaps: percent,
        ..Default::default()
    }
}

fn compensated() -> PrimitiveCommon {
    PrimitiveCommon {
        uv_compensation: true,
        ..Default::default()
    }
}

/// UV length over surface length along every polygon edge whose UV and
/// position both move.
fn edge_ratios(mesh: &Mesh) -> Vec<f64> {
    let uvs = &mesh.uv_maps[PRIMITIVE_UV_MAP];
    let mut ratios = Vec::new();
    for (face, corners) in mesh.faces.iter().zip(uvs) {
        let n = face.vertices.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let world = mesh.vertices[face.vertices[i] as usize]
                .distance(mesh.vertices[face.vertices[j] as usize]);
            let uv = corners[i].unwrap().distance(corners[j].unwrap());
            if world > 1e-6 && uv > 1e-9 {
                ratios.push(uv / world);
            }
        }
    }
    ratios
}

fn span(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

// ---- PR-03 Gaps ----

#[test]
fn gaps_map_the_whole_layout_into_g_to_one_minus_g() {
    let (cube, sphere, cylinder) = with_common(PrimitiveCommon::default());
    let (cube_g, sphere_g, cylinder_g) = with_common(gaps(10.));
    for (plain, gapped) in [
        (cube.mesh().unwrap(), cube_g.mesh().unwrap()),
        (sphere.mesh().unwrap(), sphere_g.mesh().unwrap()),
        (cylinder.mesh().unwrap(), cylinder_g.mesh().unwrap()),
    ] {
        assert_eq!(plain.vertices, gapped.vertices, "points never move");
        for (a, b) in texture(&plain).iter().zip(texture(&gapped)) {
            let want = DVec2::splat(0.1) + *a * 0.8;
            assert!((b - want).length() < EPS, "{a} -> {b}, want {want}");
        }
    }
    // PR-03 measured case: a face at u 0.25..0.5 moves to 0.3..0.5.
    assert!((0.1 + 0.25 * 0.8 - 0.3_f64).abs() < EPS);
}

#[test]
fn gaps_reach_torus_and_capsule_and_refuse_out_of_range() {
    let torus = TorusParameters::default();
    let gapped = TorusParameters {
        common: gaps(20.),
        ..Default::default()
    };
    let (a, b) = (
        ShapeParameters::Torus(torus).geometry().unwrap(),
        ShapeParameters::Torus(gapped).geometry().unwrap(),
    );
    for (p, q) in texture(&a).iter().zip(texture(&b)) {
        assert!((q - (DVec2::splat(0.2) + *p * 0.6)).length() < EPS);
    }
    let capsule = CapsuleParameters {
        common: gaps(5.),
        ..Default::default()
    };
    let (lo, hi) = span(
        texture(&ShapeParameters::Capsule(capsule).geometry().unwrap())
            .iter()
            .map(|uv| uv.y),
    );
    assert!(lo >= 0.05 - EPS && hi <= 0.95 + EPS);
    let (cube, ..) = with_common(gaps(60.));
    assert!(cube.mesh().is_err(), "Gaps above 50% is refused");
    let (cube, ..) = with_common(gaps(-1.));
    assert!(cube.mesh().is_err());
}

// ---- PR-04 Distortion Compensation ----

#[test]
fn compensated_cube_has_one_scale_and_fits_by_its_longer_side() {
    let cube = CubeShape {
        size: DVec3::new(3., 1., 1.),
        segments: [3, 1, 1],
        common: compensated(),
        ..Default::default()
    };
    let mesh = cube.mesh().unwrap();
    let ratios = edge_ratios(&mesh);
    let (lo, hi) = span(ratios.iter().copied());
    assert!(hi - lo < 1e-9, "U and V share one scale: {lo}..{hi}");
    let uvs = texture(&mesh);
    let (u0, u1) = span(uvs.iter().map(|uv| uv.x));
    let (v0, v1) = span(uvs.iter().map(|uv| uv.y));
    assert!(u0.abs() < EPS && v0.abs() < EPS, "anchored at (0, 0)");
    assert!((u1.max(v1) - 1.).abs() < EPS, "the longer side fills 0..1");
    assert!(v1 < 1., "the shorter side is less than 1");
    // Off, the same cube stretches each face to its cell.
    let plain = CubeShape {
        common: PrimitiveCommon::default(),
        ..cube
    };
    let (lo, hi) = span(edge_ratios(&plain.mesh().unwrap()).into_iter());
    assert!(hi - lo > 0.01);
    assert_eq!(plain.mesh().unwrap().vertices, mesh.vertices);
}

#[test]
fn compensated_sphere_halves_v() {
    // PR-04: around is pi and pole to pole is pi/2 at radius 0.5.
    let sphere = SphereShape {
        sides: 8,
        segments: 4,
        common: compensated(),
        ..Default::default()
    };
    let uvs = texture(&sphere.mesh().unwrap());
    let (u0, u1) = span(uvs.iter().map(|uv| uv.x));
    let (v0, v1) = span(uvs.iter().map(|uv| uv.y));
    assert!(u0.abs() < EPS && (u1 - 1.).abs() < EPS);
    assert!(v0.abs() < EPS && (v1 - 0.5).abs() < 1e-6, "v 0..{v1}");
}

#[test]
fn compensated_cylinder_keeps_real_proportions_on_wall_and_caps() {
    let cylinder = CylinderShape {
        sides: 64,
        segments: 2,
        common: compensated(),
        ..Default::default()
    };
    let mesh = cylinder.mesh().unwrap();
    // Chords against arcs differ a little on the wall; 64 sides keeps it
    // well under 0.1%.
    let (lo, hi) = span(edge_ratios(&mesh).into_iter());
    assert!((hi - lo) / hi < 1e-3, "one scale: {lo}..{hi}");
    let uvs = texture(&mesh);
    let (u0, u1) = span(uvs.iter().map(|uv| uv.x));
    let (v0, v1) = span(uvs.iter().map(|uv| uv.y));
    assert!(u0.abs() < 1e-6 && v0.abs() < EPS);
    assert!((u1.max(v1) - 1.).abs() < 1e-6);
}

#[test]
fn compensated_torus_and_capsule_scale_their_sheets() {
    let torus = TorusParameters {
        common: compensated(),
        ..Default::default()
    };
    let uvs = texture(&ShapeParameters::Torus(torus).geometry().unwrap());
    let (_, u1) = span(uvs.iter().map(|uv| uv.x));
    let (_, v1) = span(uvs.iter().map(|uv| uv.y));
    // Ring circumference pi against a tube of radius 0.25: pi/2.
    assert!(
        (u1 - 1.).abs() < EPS && (v1 - 0.5).abs() < 1e-6,
        "{u1} {v1}"
    );
    let capsule = CapsuleParameters {
        common: compensated(),
        ..Default::default()
    };
    let uvs = texture(&ShapeParameters::Capsule(capsule).geometry().unwrap());
    let (_, u1) = span(uvs.iter().map(|uv| uv.x));
    let (_, v1) = span(uvs.iter().map(|uv| uv.y));
    // Body 1 m plus two quarter circles of 0.25: about 1.785 m tall
    // against 1.571 m round, so V fills 0..1.
    assert!((v1 - 1.).abs() < EPS && u1 < 0.9 && u1 > 0.85, "{u1} {v1}");
}

// ---- PR-05 Patch ----

#[test]
fn cube_patch_makes_subdivision_polygons_with_the_same_points_and_uvs() {
    let plain = CubeShape::default().mesh().unwrap();
    let patch = CubeShape {
        patch: true,
        ..Default::default()
    }
    .mesh()
    .unwrap();
    assert_eq!(plain.vertices, patch.vertices);
    assert_eq!(texture(&plain), texture(&patch));
    assert_eq!(
        patch.attributes.representations,
        vec![PolygonRepresentation::Subdivs; patch.faces.len()]
    );
}

// ---- PR-06 Cylinder Bulge ----

fn ring_point(bulge: f64, sides: u32, side: usize) -> DVec2 {
    let mesh = CylinderShape {
        sides,
        bulge,
        ..Default::default()
    }
    .mesh()
    .unwrap();
    let p = mesh.vertices[side];
    DVec2::new(p.x, p.z)
}

#[test]
fn cylinder_bulge_is_the_measured_superellipse() {
    // PR-06 cases on a 16-sided cylinder of radius 0.5.
    for (bulge, want) in [
        (0., 0.5),
        (0.5, 0.53589),
        (1., 0.56123),
        (2., 0.5946),
        (-0.5, 0.44545),
    ] {
        let r = ring_point(bulge, 16, 2).length();
        assert!((r - want).abs() < 5e-5, "Bulge {bulge}: 45° at {r}");
    }
    let p = ring_point(0.5, 16, 1);
    assert!((p.length() - 0.52347).abs() < 5e-5);
    assert!((p.y.atan2(p.x).to_degrees() - 26.29).abs() < 5e-3);
    // Points on the axes don't move; a 4-sided cylinder doesn't change.
    for side in [0, 4, 8, 12] {
        assert!((ring_point(1., 16, side) - ring_point(0., 16, side)).length() < EPS);
    }
    let square = |b| {
        CylinderShape {
            sides: 4,
            bulge: b,
            ..Default::default()
        }
        .mesh()
        .unwrap()
        .vertices
    };
    let (a, b) = (square(0.), square(2.));
    assert!(a.iter().zip(&b).all(|(p, q)| p.distance(*q) < EPS));
    let refused = CylinderShape {
        bulge: -1.9,
        ..Default::default()
    };
    assert!(refused.mesh().is_err());
}

#[test]
fn cylinder_bulge_moves_every_ring_and_the_caps_follow() {
    let shape = CylinderShape {
        sides: 16,
        segments: 3,
        bulge: 1.,
        caps: [CylinderCap::Quads, CylinderCap::Radial],
        ..Default::default()
    };
    let mesh = shape.mesh().unwrap();
    let outline = |ring: usize| -> Vec<DVec2> {
        (0..16)
            .map(|i| {
                let p = mesh.vertices[ring * 16 + i];
                DVec2::new(p.x, p.z)
            })
            .collect()
    };
    for ring in 1..4 {
        assert_eq!(outline(ring), outline(0), "ring {ring}");
    }
    // The wall strip is unchanged; the cap UVs follow the new outline.
    let plain = CylinderShape {
        bulge: 0.,
        ..shape.clone()
    }
    .mesh()
    .unwrap();
    let walls = 16 * 3;
    let uv = |m: &Mesh| m.uv_maps[PRIMITIVE_UV_MAP].clone();
    assert_eq!(uv(&mesh)[..walls], uv(&plain)[..walls]);
    let caps = &uv(&mesh)[walls..];
    let rim_uv = caps
        .iter()
        .flatten()
        .map(|uv| (uv.unwrap() - DVec2::new(0.25, 0.75)).length())
        .fold(0., f64::max);
    assert!(rim_uv > 0.24 * 1.1, "the bottom cap island squares off");
}

// ---- PR-01 Min / Max, PR-02 Flip Plane ----

#[test]
fn torus_min_max_set_position_and_size() {
    let mut t = TorusParameters::default();
    assert_eq!(t.min(), DVec3::splat(-0.25));
    assert_eq!(t.max(), DVec3::splat(0.25));
    t.set_bound(0, false, -1.).unwrap();
    t.set_bound(0, true, 2.).unwrap();
    assert!((t.position.x - 0.5).abs() < EPS);
    assert!((t.radius().x - 1.5).abs() < EPS);
    let mesh = ShapeParameters::Torus(t.clone()).geometry().unwrap();
    let (lo, hi) = span(mesh.vertices.iter().map(|p| p.x));
    assert!(
        (lo + 4.).abs() < 1e-6 && (hi - 5.).abs() < 1e-6,
        "{lo}..{hi}"
    );
    assert!(t.set_bound(0, true, -3.).is_err(), "Max below Min");
}

#[test]
fn capsule_min_max_set_position_and_size() {
    let mut c = CapsuleParameters::default();
    assert_eq!(c.min(), DVec3::new(-0.25, -0.75, -0.25));
    c.set_bound(1, false, -2.).unwrap();
    c.set_bound(1, true, 1.).unwrap();
    assert!((c.position.y + 0.5).abs() < EPS && (c.radius.y - 1.5).abs() < EPS);
    let mesh = ShapeParameters::Capsule(c).geometry().unwrap();
    let (lo, hi) = span(mesh.vertices.iter().map(|p| p.y));
    assert!(
        (lo + 2.).abs() < 1e-9 && (hi - 1.).abs() < 1e-9,
        "{lo}..{hi}"
    );
}

#[test]
fn flip_plane_changes_nothing_in_typed_creation() {
    let flip = PrimitiveCommon {
        flip_plane: true,
        ..Default::default()
    };
    let (cube, sphere, cylinder) = with_common(flip);
    let (c0, s0, y0) = with_common(PrimitiveCommon::default());
    assert_eq!(cube.mesh().unwrap().vertices, c0.mesh().unwrap().vertices);
    assert_eq!(sphere.mesh().unwrap().vertices, s0.mesh().unwrap().vertices);
    assert_eq!(
        cylinder.mesh().unwrap().vertices,
        y0.mesh().unwrap().vertices
    );
    let torus = |common| {
        ShapeParameters::Torus(TorusParameters {
            common,
            ..Default::default()
        })
        .geometry()
        .unwrap()
    };
    let (a, b) = (torus(flip), torus(PrimitiveCommon::default()));
    assert_eq!(a.vertices, b.vertices);
    assert_eq!(texture(&a), texture(&b));
}
