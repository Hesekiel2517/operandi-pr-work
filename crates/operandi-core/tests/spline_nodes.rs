//! Spline Nodes (SPLINE-BEZIER.md, SPB-01..18): a row of node items bends a
//! mesh along the curve through them.
use crate::mesh_stack_tools::with_base;
use glam::DVec3;
use operandi_core::add_deformer::SplineSetup;
use operandi_core::meshop_spline_nodes::own_values;
use operandi_core::*;
use serde_json::json;

const NODES: &str = "deform.splineNodes.item";

fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("a command")
        .map(|_| ())
}

/// The table's points at rest.
const POINTS: [[f64; 3]; 8] = [
    [-0.8, 0., 0.],
    [-0.25, 0., 0.],
    [-0.25, 0.2, -0.15],
    [0., 0.1, 0.],
    [0.25, 0., 0.],
    [0.25, 0.2, -0.15],
    [0.5, 0.1, 0.],
    [0.8, 0., 0.],
];

fn points() -> Mesh {
    Mesh {
        vertices: POINTS.map(DVec3::from_array).to_vec(),
        ..Mesh::default()
    }
}

fn nodes(e: &Editor, item: u64) -> Vec<u64> {
    let ops = &e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops;
    let op = ops.last().unwrap();
    assert_eq!(op.kind.type_id(), NODES);
    own_values(&op.kind.values()).unwrap().nodes
}

fn made(number: u32) -> (Editor, u64, Vec<u64>) {
    let (mut e, id) = with_base(points());
    run(
        &mut e,
        &format!("deform.spline.create number:{number} axis:x length:1"),
    )
    .unwrap();
    let nodes = nodes(&e, id);
    (e, id, nodes)
}

fn set(e: &mut Editor, item: u64, values: serde_json::Value) {
    let op = e.scene.item(item).unwrap().mesh_stack.as_ref().unwrap().ops[0].id;
    e.scene.select_item(Some(item));
    e.dispatch(Command::MeshOpSet {
        op: mesh_stack_editor::OpRef { item, op },
        values: values.as_object().unwrap().clone(),
    })
    .unwrap();
}

fn lift(e: &mut Editor, item: u64, by: DVec3) {
    e.scene.item_mut(item).unwrap().transform.translation += by;
}

fn shown(e: &Editor, item: u64) -> Vec<DVec3> {
    let s = e.evaluated(evaluate::Purpose::Final);
    s.item(item).unwrap().mesh.open().vertices.clone()
}

fn near(got: &[DVec3], want: &[[f64; 3]], tol: f64, what: &str) {
    for (n, (g, w)) in got.iter().zip(want).enumerate() {
        let far = g.distance(DVec3::from_array(*w));
        assert!(far < tol, "{what}, point {n}: {g} isn't {w:?} ({far})");
    }
}

/// The measured table: three nodes, one moved.
#[test]
fn a_moved_node_gives_the_measured_places() {
    // The rule fits the measured numbers this well.
    const FIT: f64 = 0.009;
    let (mut e, id, n) = made(3);
    lift(&mut e, n[1], DVec3::Y * 0.3);
    let middle = [
        [-0.757, -0.155, 0.],
        [-0.263, 0.178, 0.],
        [-0.384, 0.337, -0.15],
        [0.002, 0.4, 0.],
        [0.264, 0.177, 0.],
        [0.386, 0.336, -0.15],
        [0.551, 0.086, 0.],
        [0.757, -0.154, 0.],
    ];
    near(&shown(&e, id), &middle, FIT, "middle");
    set(&mut e, id, json!({ "elastic": 0. }));
    let kept = [
        [-0.757, -0.155, 0.],
        [-0.3, 0.149, 0.],
        [-0.424, 0.306, -0.15],
        [-0.123, 0.377, 0.],
        [0.15, 0.254, 0.],
        [0.249, 0.428, -0.15],
        [0.414, 0.185, 0.],
        [0.587, -0.08, 0.],
    ];
    near(&shown(&e, id), &kept, FIT, "Elastic 0");
    let (mut e, id, n) = made(3);
    lift(&mut e, n[2], DVec3::Y * 0.3);
    let last = [
        [-0.8, 0.001, 0.],
        [-0.229, -0.02, 0.],
        [-0.217, 0.179, -0.15],
        [0.002, 0.106, 0.],
        [0.275, 0.148, 0.],
        [0.161, 0.313, -0.15],
        [0.449, 0.386, 0.],
        [0.757, 0.454, 0.],
    ];
    near(&shown(&e, id), &last, FIT, "last");
    lift(&mut e, n[2], DVec3::Z * 0.2);
    let both = [
        [-0.8, 0.001, 0.001],
        [-0.22, -0.021, -0.014],
        [-0.215, 0.179, -0.164],
        [0.015, 0.112, 0.008],
        [0.282, 0.153, 0.102],
        [0.229, 0.337, -0.059],
        [0.451, 0.387, 0.191],
        [0.743, 0.446, 0.297],
    ];
    near(&shown(&e, id), &both, FIT, "last, two ways");
}

/// Elastic: the part between the ends stretches evenly, points past the
/// last node move along; at 0 % the mesh keeps its length.
#[test]
fn elastic_stretches_between_the_ends() {
    let (mut e, id, n) = made(2);
    lift(&mut e, n[1], DVec3::X * 0.4);
    let want = POINTS.map(|[x, y, z]| {
        let on = (x + 0.5).clamp(0., 1.);
        [x + on * 0.4, y, z]
    });
    near(&shown(&e, id), &want, 1e-9, "100 %");
    set(&mut e, id, json!({ "elastic": 0. }));
    near(&shown(&e, id), &POINTS, 1e-9, "0 %");
}

/// SPB-01, SPB-16: a new spline changes nothing, not by a hair, and nodes
/// all moved alike move every point by that.
#[test]
fn nodes_at_rest_change_nothing_and_a_whole_move_is_exact() {
    let (mut e, id, n) = made(4);
    assert_eq!(shown(&e, id), points().vertices);
    let by = DVec3::new(0.3, -1., 2.);
    n.iter().for_each(|&n| lift(&mut e, n, by));
    let want = POINTS.map(|p| (DVec3::from_array(p) + by).to_array());
    near(&shown(&e, id), &want, 1e-9, "whole move");
}

/// SPB-17: the mesh item moved with its nodes at rest just moves; with one
/// moved, its points are tied anew.
#[test]
fn moving_the_mesh_item_ties_it_anew() {
    let (mut e, id, n) = made(3);
    lift(&mut e, id, DVec3::X * 0.2);
    assert_eq!(shown(&e, id), points().vertices);
    lift(&mut e, n[1], DVec3::Y * 0.3);
    let moved = shown(&e, id);
    lift(&mut e, id, DVec3::X * -0.2);
    assert!((shown(&e, id)[3] - moved[3]).length() > 0.01);
}

/// SPB-02: in Setup mode a node moves its setup place and bends nothing,
/// neither then nor afterwards.
#[test]
fn setup_mode_moves_the_setup_place() {
    let (mut e, id, n) = made(3);
    run(&mut e, "operandi.anim.setup on:true").unwrap();
    e.scene.select_item(Some(n[1]));
    run(&mut e, "transform.channel pos.Y 0.3").unwrap();
    assert_eq!(shown(&e, id), points().vertices);
    run(&mut e, "operandi.anim.setup on:false").unwrap();
    assert_eq!(e.scene.item(n[1]).unwrap().transform.translation.y, 0.3);
    assert_eq!(shown(&e, id), points().vertices);
    run(&mut e, "transform.channel pos.Y 0.5").unwrap();
    assert!((shown(&e, id)[3].y - 0.3).abs() < 0.02);
}

/// DFT-12: where the nodes are made; the mesh stays selected, the step is
/// picked, one undo step takes it all back, and a file keeps the bend.
#[test]
fn the_command_makes_the_nodes_and_one_undo_step() {
    let (mut e, id, n) = made(3);
    let places: Vec<DVec3> = (n.iter())
        .map(|&n| e.scene.item(n).unwrap().transform.translation)
        .collect();
    assert_eq!(places, [-0.5, 0., 0.5].map(|x| DVec3::X * x));
    assert!(n.iter().all(|&n| e.scene.item(n).unwrap().parent.is_none()));
    assert_eq!(e.scene.selection.item, Some(id));
    assert!(e.meshop_row.unwrap().op.is_some());
    lift(&mut e, n[1], DVec3::Y * 0.3);
    let bent = shown(&e, id);
    let text = serde_json::to_string(&e.scene).unwrap();
    let mut back = Editor {
        scene: serde_json::from_str(&text).unwrap(),
        ..Editor::default()
    };
    assert_eq!(shown(&back, id), bent);
    lift(&mut e, n[1], DVec3::Y * -0.3);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.items.len(), 1);
    assert!(e.scene.item(id).unwrap().mesh_stack.is_none());
    for (line, why) in [
        ("deform.spline.create number:1 axis:x length:1", "2 to 100"),
        ("deform.spline.create number:3 axis:x length:0", "above 0"),
        ("deform.spline.create useMesh:true", "no curve"),
    ] {
        assert!(run(&mut e, line).unwrap_err().contains(why), "{line}");
        assert_eq!(e.scene.items.len(), 1, "{line}");
    }
}

/// DFT-18, ours: the window starts along the mesh's longest side.
#[test]
fn the_window_starts_along_the_longest_side() {
    let tall = cube_geometry(DVec3::ZERO, DVec3::new(0.2, 3., 1.)).unwrap();
    let (e, _) = with_base(tall);
    let SplineSetup::Along {
        number,
        axis,
        length,
    } = e.spline_start().unwrap()
    else {
        panic!("a curve");
    };
    assert_eq!((number, axis), (3, 1));
    assert!((length - 3.).abs() < 1e-9);
}

/// Deleted nodes: the rest go on; fewer than two bend nothing, with a note.
#[test]
fn deleted_nodes_leave_a_note_not_a_broken_mesh() {
    let (mut e, id, n) = made(3);
    lift(&mut e, n[0], DVec3::Y * 0.3);
    for gone in [n[1], n[2]] {
        e.scene.select_item(Some(gone));
        e.dispatch(Command::DeleteItem).unwrap();
        assert_eq!(shown(&e, id) == points().vertices, gone == n[2]);
    }
    let item = e.scene.item(id).unwrap();
    let status = &e.mesh_stack.current(&e.scene, item).unwrap().statuses[0];
    assert!(
        format!("{status:?}").contains("two or more nodes"),
        "{status:?}"
    );
}
