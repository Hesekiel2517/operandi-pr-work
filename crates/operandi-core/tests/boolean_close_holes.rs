//! Boolean's Close Holes (BOOL-19): meshes that aren't closed solids are
//! repaired on a copy, then cut. Off, they are refused as before.
use glam::DVec3;
use operandi_core::mesh_stack_items::BOOLEAN_OP;
use operandi_core::*;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};

const CORNERS: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: "Own".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// A cube of side 2 with its least corner at `lo`, welded.
fn cube(lo: f64) -> Mesh {
    let at = |x: f64, y: f64, z: f64| DVec3::splat(lo) + DVec3::new(x, y, z);
    let mut m = Mesh::default();
    for z in [0., 2.] {
        m.vertices
            .extend([at(0., 0., z), at(2., 0., z), at(2., 2., z), at(0., 2., z)]);
    }
    let polygons = CORNERS.map(|c| face(c.map(|v| v as u32).to_vec()));
    m.faces.extend(polygons);
    m
}

/// The same with four points of its own for every side.
fn unwelded(m: &Mesh) -> Mesh {
    let mut out = Mesh::default();
    for f in m.faces.iter() {
        let first = out.vertices.len() as u32;
        let places = f.vertices.iter().map(|&v| m.vertices[v as usize]);
        out.vertices.extend(places);
        out.faces
            .push(face((first..out.vertices.len() as u32).collect()));
    }
    out
}

fn flip(m: &mut Mesh, f: usize) {
    m.faces[f].vertices[1..].reverse();
}

/// `m` with its odd edges marked, as an import marks them.
fn marked(mut m: Mesh) -> Mesh {
    m.attributes.extrude_edge_uses = interchange::edge_exceptions(&m);
    m
}

fn volume(m: &Mesh) -> f64 {
    let fans = m.faces.iter().flat_map(|f| {
        let v: Vec<DVec3> = f.vertices.iter().map(|&i| m.vertices[i as usize]).collect();
        (1..v.len() - 1)
            .map(|i| v[0].dot(v[i].cross(v[i + 1])))
            .collect::<Vec<f64>>()
    });
    fans.sum::<f64>() / 6.
}

fn closed(m: &Mesh) -> bool {
    let mut uses: HashMap<(u32, u32), i32> = HashMap::new();
    for f in m.faces.iter() {
        for i in 0..f.vertices.len() {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % f.vertices.len()]);
            *uses.entry((a, b)).or_default() += 1;
        }
    }
    uses.iter()
        .all(|(&(a, b), &n)| n == 1 && uses.contains_key(&(b, a)))
}

fn scene(target: Mesh, driver: Mesh) -> (Editor, [u64; 2]) {
    let mut e = Editor::default();
    let ids = [target, driver].map(|m| {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.mesh = m.into();
        item.id
    });
    e.dispatch(Command::SelectItem(Some(ids[0]))).unwrap();
    (e, ids)
}

fn cut(e: &mut Editor, op: BooleanOp, driver: u64, close_holes: bool) -> Result<()> {
    e.dispatch(Command::Boolean(BooleanOptions {
        op,
        drive: DriveMesh::Item,
        item: Some(driver),
        close_holes,
        ..Default::default()
    }))
}

/// Refused without Close Holes; with it, the true volumes, one undo step and
/// an untouched driver.
fn repaired(what: &str, target: &Mesh, driver: &Mesh) {
    let [target, driver] = [target, driver].map(|m| marked(m.clone()));
    let ops = [BooleanOp::Union, BooleanOp::Intersect, BooleanOp::Subtract];
    for (op, expected) in ops.into_iter().zip([15., 1., 7.]) {
        let (mut e, [a, b]) = scene(target.clone(), driver.clone());
        let before = e.scene.items.clone();
        assert!(cut(&mut e, op, b, false).is_err(), "{what} {op:?}");
        assert_eq!(e.scene.items, before, "{what} {op:?}: refused, unchanged");
        cut(&mut e, op, b, true).unwrap_or_else(|why| panic!("{what} {op:?}: {why}"));
        let m = &e.scene.item(a).unwrap().mesh;
        assert!(closed(m), "{what} {op:?}");
        assert!((volume(m) - expected).abs() < 1e-9, "{what} {op:?}");
        m.validate().unwrap();
        let used: usize = m.used_points_count();
        assert_eq!(used, m.vertices.len(), "{what} {op:?}: no stray points");
        assert_eq!(*e.scene.item(b).unwrap().mesh, driver, "{what} {op:?}");
        let after = e.scene.items.clone();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene.items, before, "{what} {op:?}: undo");
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene.items, after, "{what} {op:?}: redo");
    }
}

trait UsedPoints {
    fn used_points_count(&self) -> usize;
}
impl UsedPoints for Mesh {
    fn used_points_count(&self) -> usize {
        let mut used: Vec<u32> = self.faces.iter().flat_map(|f| f.vertices.clone()).collect();
        used.sort_unstable();
        used.dedup();
        used.len()
    }
}

type Spoil = fn(&mut Mesh);

#[test]
fn messy_cubes_cut_like_clean_ones() {
    let clean = [cube(0.), cube(1.)];
    let mess: [(&str, Spoil); 7] = [
        ("a side missing", |m| {
            m.faces.remove(1);
        }),
        ("two sides missing", |m| {
            m.faces.remove(5);
            m.faces.remove(3);
        }),
        ("unwelded", |m| *m = unwelded(m)),
        ("a side flipped", |m| flip(m, 2)),
        ("inside out", |m| (0..6).for_each(|f| flip(m, f))),
        ("a side doubled", |m| {
            let again = m.faces[4].clone();
            m.faces.push(again);
        }),
        ("all of it", |m| {
            m.faces.remove(1);
            *m = unwelded(m);
            flip(m, 2);
            let first = m.vertices.len() as u32;
            let again: Vec<DVec3> = (m.faces[3].vertices.iter())
                .map(|&v| m.vertices[v as usize])
                .collect();
            m.vertices.extend(again);
            m.faces.push(face((first..first + 4).collect()));
        }),
    ];
    for (what, spoil) in mess {
        let [mut a, mut b] = clean.clone();
        spoil(&mut a);
        repaired(&format!("target, {what}"), &a, &clean[1]);
        spoil(&mut b);
        repaired(&format!("driver, {what}"), &clean[0], &b);
        repaired(&format!("both, {what}"), &a, &b);
    }
}

/// A hole round a missing corner isn't flat: triangles cover it.
#[test]
fn a_hole_that_isnt_flat_closes() {
    let mut ball = Mesh::default();
    let (sides, rows) = (24u32, 12u32);
    for r in 0..=rows {
        for s in 0..sides {
            let (up, round) = (
                std::f64::consts::PI * f64::from(r) / f64::from(rows),
                std::f64::consts::TAU * f64::from(s) / f64::from(sides),
            );
            let p = DVec3::new(up.sin() * round.cos(), up.sin() * round.sin(), up.cos());
            ball.vertices.push(p);
        }
    }
    let at = |r: u32, s: u32| r * sides + s % sides;
    for r in 0..rows {
        for s in 0..sides {
            let ring = match r {
                0 => vec![at(0, 0), at(1, s), at(1, s + 1)],
                r if r == rows - 1 => vec![at(r, s + 1), at(r, s), at(rows, 0)],
                r => vec![at(r, s), at(r + 1, s), at(r + 1, s + 1), at(r, s + 1)],
            };
            ball.faces.push(face(ring));
        }
    }
    let whole = volume(&ball);
    // Rows 5 and 6, a quarter of the way round.
    let torn = |r: usize, s: usize| (5..7).contains(&r) && s < 6;
    let mut i = 0;
    ball.faces.retain(|_| {
        let (r, s) = (i / sides as usize, i % sides as usize);
        i += 1;
        !torn(r, s)
    });
    let (mut e, [a, b]) = scene(ball, cube(0.5));
    assert!(cut(&mut e, BooleanOp::Union, b, false).is_err());
    cut(&mut e, BooleanOp::Union, b, true).unwrap();
    let m = &e.scene.item(a).unwrap().mesh;
    assert!(closed(m));
    let expected = whole + 8.;
    assert!(volume(m) < expected && volume(m) > expected * 0.9);
}

/// What has no inside, or can't be told, stays refused and unchanged.
#[test]
fn what_cant_be_repaired_stays_refused() {
    let mut sheet = cube(0.);
    sheet.faces.truncate(1);
    let mut with_sheet = cube(0.);
    let first = with_sheet.vertices.len() as u32;
    with_sheet
        .vertices
        .extend([[5., 0., 0.], [6., 0., 0.], [6., 1., 0.], [5., 1., 0.]].map(DVec3::from));
    with_sheet.faces.push(face((first..first + 4).collect()));
    for (what, m) in [("a sheet", sheet), ("a sheet beside a cube", with_sheet)] {
        let (mut e, [_, b]) = scene(m, cube(1.));
        let before = e.scene.items.clone();
        let why = cut(&mut e, BooleanOp::Subtract, b, true).unwrap_err();
        assert!(why.contains("open edge"), "{what}: {why}");
        assert!(why.contains("Close Holes can't repair it"), "{what}: {why}");
        assert_eq!(e.scene.items, before, "{what}");
    }
}

/// Sound meshes come out the same with the option on.
#[test]
fn a_sound_mesh_isnt_touched() {
    let mut results = [false, true].map(|close| {
        let (mut e, [a, b]) = scene(cube(0.), cube(1.));
        cut(&mut e, BooleanOp::Subtract, b, close).unwrap();
        (*e.scene.item(a).unwrap().mesh).clone()
    });
    let [off, on] = &mut results;
    assert_eq!(off, on);
}

/// Joined points keep what each polygon had: weights that differ go to the
/// corners, and a crease stays on its edge.
#[test]
fn weights_and_creases_survive_the_joining() {
    let mut a = unwelded(&cube(0.));
    let weights: BTreeMap<u32, f64> = (0..24).map(|v| (v, f64::from(v / 4))).collect();
    a.attributes.point_weights.insert("Side".into(), weights);
    // The edge from (0,0,0) to (2,0,0), on the third side.
    a.attributes.creases.push(MeshCrease {
        a: 8,
        b: 9,
        weight: 1.,
    });
    let (mut e, [id, b]) = scene(a, cube(1.));
    cut(&mut e, BooleanOp::Subtract, b, true).unwrap();
    let m = &e.scene.item(id).unwrap().mesh;
    let maps = &m.attributes;
    for (f, face) in m.faces.iter().enumerate() {
        let points: Vec<DVec3> = (face.vertices.iter())
            .map(|&v| m.vertices[v as usize])
            .collect();
        let on = |k: usize, at: f64| points.iter().all(|p| (p[k] - at).abs() < 1e-9);
        let sides = [
            on(2, 0.),
            on(2, 2.),
            on(1, 0.),
            on(0, 2.),
            on(1, 2.),
            on(0, 0.),
        ];
        let Some(side) = sides.iter().position(|&s| s) else {
            continue;
        };
        for (c, v) in face.vertices.iter().enumerate() {
            let own = maps.corner_weights.get("Side").and_then(|r| r[f][c]);
            let value = own.or(maps.point_weights["Side"].get(v).copied());
            assert_eq!(value, Some(side as f64), "side {side}, corner {c}");
        }
    }
    assert_eq!(maps.creases.len(), 1);
    let crease = &maps.creases[0];
    let ends = [crease.a, crease.b].map(|v| m.vertices[v as usize]);
    assert!(ends.iter().all(|p| p.y == 0. && p.z == 0.));
}

#[test]
fn the_mesh_stack_step_has_it_and_saves_it() {
    let mut open = cube(0.);
    open.faces.remove(1);
    let (mut e, [a, b]) = scene(open, cube(1.));
    e.dispatch(Command::MeshOpCreate(BOOLEAN_OP.into()))
        .unwrap();
    let step = |e: &mut Editor, values: serde_json::Value| {
        let stack = e.scene.item(a).unwrap().mesh_stack.as_ref().unwrap();
        let op = mesh_stack_editor::OpRef {
            item: a,
            op: stack.ops.last().unwrap().id,
        };
        let values = values.as_object().unwrap().clone();
        e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    };
    let result = |e: &mut Editor| {
        let done = e.mesh_stack.current(&e.scene, e.scene.item(a).unwrap());
        (*done.unwrap().mesh).clone()
    };
    step(&mut e, json!({"mode": 2, "driver": b}));
    assert_eq!(result(&mut e).faces.len(), 5, "refused: the mesh as it was");
    let closing = scene_features::version_of("boolean_close_holes").unwrap();
    let version = |e: &Editor| {
        let saved = persistence::encode(&e.scene).unwrap();
        let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        saved["version"].as_u64().unwrap()
    };
    assert!(version(&e) < u64::from(closing));
    step(&mut e, json!({"closeHoles": true}));
    let cut = result(&mut e);
    assert!(closed(&cut));
    assert!((volume(&cut) - 7.).abs() < 1e-9);
    assert_eq!(version(&e), u64::from(closing));
    e.scene = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(result(&mut e), cut, "saved and opened again");
}
