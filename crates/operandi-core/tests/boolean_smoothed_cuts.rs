//! Boolean on Subdivision and Catmull-Clark meshes (BSM-Q01 in
//! docs/questions/boolean-smoothed-cuts.md): a 1 m cube and a bar through it.
use glam::DVec3;
use operandi_core::mesh_stack_items::BOOLEAN_OP;
use operandi_core::subdivision::{SubdivisionSettings, display_surface};
use operandi_core::*;
use serde_json::json;
use std::collections::HashMap;
use {PolygonRepresentation as Kind, operandi_core::mesh_stack::OpStatus};

const BAR: DVec3 = DVec3::new(0.4, 2., 0.4);
const SMOOTHED: [Kind; 2] = [Kind::Subdivs, Kind::CatmullClark];
const LEVEL: u8 = 3;

fn solid(size: DVec3, kind: Kind) -> Mesh {
    let mut mesh = cube_geometry(DVec3::ZERO, size).unwrap();
    mesh.attributes.representations = vec![kind; mesh.faces.len()];
    mesh
}

fn item(e: &mut Editor, mesh: Mesh) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = mesh.into();
    item.id
}

/// The Boolean step's result, `cutter` working on `target`.
fn step(target: Mesh, cutter: Mesh, mode: u32) -> Mesh {
    let mut e = Editor::default();
    let driver = item(&mut e, cutter);
    let id = item(&mut e, target);
    e.dispatch(Command::MeshOpCreate(BOOLEAN_OP.into()))
        .unwrap();
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let op = mesh_stack_editor::OpRef {
        item: id,
        op: stack.ops[0].id,
    };
    let values = json!({"mode": mode, "driver": driver});
    let values = values.as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let r = e.mesh_stack.current(&e.scene, e.scene.item(id).unwrap());
    let r = r.unwrap();
    assert_eq!(r.statuses, [OpStatus::Ok]);
    (*r.mesh).clone()
}

/// `mesh` as the 3D view draws it.
fn drawn(mesh: &Mesh) -> Mesh {
    let settings = SubdivisionSettings {
        subdivision_level: LEVEL,
        catmull_clark_level: LEVEL,
        ..Default::default()
    };
    display_surface(mesh, &settings).unwrap().0
}

/// Edges not shared by exactly two polygons, points counted as one where
/// they lie together.
fn gaps(mesh: &Mesh) -> usize {
    let at = |v: u32| (mesh.vertices[v as usize] * 1e6).round().as_i64vec3();
    let mut uses = HashMap::new();
    for face in mesh.faces.iter() {
        let v = &face.vertices;
        for i in 0..v.len() {
            let (a, b) = (at(v[i]), at(v[(i + 1) % v.len()]));
            let key = if a.to_array() < b.to_array() {
                (a, b)
            } else {
                (b, a)
            };
            *uses.entry(key).or_insert(0) += 1;
        }
    }
    uses.values().filter(|&&n| n != 2).count()
}

#[test]
fn a_step_leaves_no_gap_along_the_cut() {
    for kind in SMOOTHED {
        for cutter in [Kind::Face, kind] {
            for mode in 0..3 {
                let out = step(solid(DVec3::ONE, kind), solid(BAR, cutter), mode);
                assert_eq!(gaps(&drawn(&out)), 0, "{kind:?} {cutter:?} mode {mode}");
            }
        }
    }
    // A plain target cut by a smoothed bar too.
    for mode in 0..3 {
        let out = step(solid(DVec3::ONE, Kind::Face), solid(BAR, SMOOTHED[1]), mode);
        assert_eq!(gaps(&drawn(&out)), 0, "mode {mode}");
    }
}

/// The cut walls stay as flat as the plain cutter's sides, and the hole
/// keeps its corners.
#[test]
fn a_plain_cutters_walls_stay_flat() {
    for kind in SMOOTHED {
        let out = step(solid(DVec3::ONE, kind), solid(BAR, Kind::Face), 2);
        assert!(out.attributes.representations.iter().all(|k| *k == kind));
        let surface = drawn(&out);
        // The smoothed side reaches a few millimetres over the hole's corners.
        let clear = 0.2 - 0.01;
        let inside = |p: &&DVec3| p.x.abs() < clear && p.z.abs() < clear;
        let over: Vec<&DVec3> = surface.vertices.iter().filter(inside).collect();
        assert!(over.is_empty(), "{kind:?} {over:?}");
        let corner = |p: &&DVec3| (p.x.abs() - 0.2).abs() < 1e-9 && (p.z.abs() - 0.2).abs() < 1e-9;
        assert!(surface.vertices.iter().filter(corner).count() >= 8);
    }
}

/// Two plain solids stay plain, and a wall with a notch in it isn't folded.
#[test]
fn plain_solids_stay_plain_and_notched_walls_stay_flat() {
    let out = step(solid(DVec3::ONE, Kind::Face), solid(BAR, Kind::Face), 2);
    assert!((out.attributes.representations.iter()).all(|k| *k == Kind::Face));
    assert!(out.attributes.creases.is_empty());
    // A smoothed bar out of a plain cube: its two pierced sides are cut in
    // pieces with notches. Drawn, they still cover the side less the hole.
    let out = step(
        solid(DVec3::ONE, Kind::Face),
        solid(BAR, Kind::CatmullClark),
        2,
    );
    let surface = drawn(&out);
    let top: Vec<f64> = (0..surface.faces.len())
        .filter(|&f| (surface.normal(f).y - 1.).abs() < 1e-9)
        .map(|f| area(&surface, f))
        .collect();
    let folded = |f: usize| (surface.normal(f).y + 1.).abs() < 1e-9;
    let at_top = |f: usize| surface.vertices[surface.faces[f].vertices[0] as usize].y > 0.49;
    assert_eq!(
        (0..surface.faces.len())
            .filter(|&f| folded(f) && at_top(f))
            .count(),
        0
    );
    let total: f64 = top.iter().sum();
    assert!((0.8..1.).contains(&total), "{total}");
}

fn area(mesh: &Mesh, f: usize) -> f64 {
    let at: Vec<DVec3> = (mesh.faces[f].vertices.iter())
        .map(|&v| mesh.vertices[v as usize])
        .collect();
    let sum: DVec3 = (0..at.len())
        .map(|i| at[i].cross(at[(i + 1) % at.len()]))
        .sum();
    sum.length() / 2.
}

/// The command makes the whole result plain (measured), so it is closed.
#[test]
fn the_command_leaves_plain_polygons() {
    for kind in SMOOTHED {
        for cutter in [Kind::Face, kind] {
            let mut e = Editor::default();
            item(&mut e, solid(BAR, cutter));
            let id = item(&mut e, solid(DVec3::ONE, kind));
            e.dispatch(Command::Boolean(BooleanOptions {
                op: BooleanOp::Subtract,
                ..Default::default()
            }))
            .unwrap();
            let mesh = &e.scene.item(id).unwrap().mesh;
            assert!((mesh.attributes.representations.iter()).all(|k| *k == Kind::Face));
            assert_eq!(gaps(&drawn(mesh)), 0);
            e.dispatch(Command::Undo).unwrap();
            let mesh = &e.scene.item(id).unwrap().mesh;
            assert!((mesh.attributes.representations.iter()).all(|k| *k == kind));
        }
    }
}
