//! Spline Nodes (SPLINE-BEZIER.md, SPB-01..18): a row of node items bends a
//! mesh along the curve through them.
use crate::mesh_stack_tools::with_base;
use glam::DVec3;
use operandi_core::add_deformer::SplineSetup;
use operandi_core::meshop_spline_nodes::own_values;
use operandi_core::*;
use serde_json::json;

const NODES: [&str; 2] = ["deform.splineNodes.item", "deform.bezierNodes.item"];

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
    assert!(NODES.contains(&op.kind.type_id()));
    own_values(&op.kind.values()).unwrap().nodes
}

fn made(number: u32) -> (Editor, u64, Vec<u64>) {
    made_by("deform.spline.create", number)
}

fn made_by(command: &str, number: u32) -> (Editor, u64, Vec<u64>) {
    let (mut e, id) = with_base(points());
    run(
        &mut e,
        &format!("{command} number:{number} axis:x length:1"),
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

/// The settings table's points at rest.
const FIVE: [[f64; 3]; 5] = [
    [-0.25, 0., 0.],
    [-0.25, 0.2, -0.15],
    [0., 0.1, 0.],
    [0.25, 0.2, -0.15],
    [0.8, 0.1, 0.],
];

fn at_five(command: &str) -> (Editor, u64, Vec<u64>) {
    let (mut e, id, n) = made_by(command, 3);
    let mesh = Mesh {
        vertices: FIVE.map(DVec3::from_array).to_vec(),
        ..Mesh::default()
    };
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    (e, id, n)
}

fn turn(e: &mut Editor, node: u64, by: DVec3) {
    e.scene.item_mut(node).unwrap().transform.rotation = by;
}

/// SPB-21..25: Use Twist, Use Scale and Slide against the measured table.
#[test]
fn the_nodes_turn_and_stretch_the_mesh_as_measured() {
    const FIT: f64 = 0.01;
    let (mut e, id, n) = at_five("deform.spline.create");
    turn(&mut e, n[1], DVec3::X * 30.);
    assert_eq!(
        shown(&e, id),
        FIVE.map(DVec3::from_array),
        "Use Twist is off"
    );
    set(&mut e, id, json!({ "twist": true }));
    let turned = [
        [-0.25, 0., 0.],
        [-0.25, 0.238, -0.077],
        [0., 0.087, 0.05],
        [0.25, 0.237, -0.079],
        [0.8, 0.1, 0.],
    ];
    near(&shown(&e, id), &turned, FIT, "turned");
    lift(&mut e, n[1], DVec3::Y * 0.3);
    let lifted = [
        [-0.263, 0.178, 0.],
        [-0.406, 0.366, -0.081],
        [0.002, 0.387, 0.05],
        [0.408, 0.364, -0.083],
        [0.809, -0.069, 0.],
    ];
    near(&shown(&e, id), &lifted, FIT, "turned and lifted");
    // SPB-21: the other two turns do nothing.
    turn(&mut e, n[1], DVec3::new(0., 40., 20.));
    let flat = shown(&e, id);
    set(&mut e, id, json!({ "twist": false }));
    assert_eq!(shown(&e, id), flat);
    turn(&mut e, n[1], DVec3::ZERO);
    set(&mut e, id, json!({ "slide": 0.2 }));
    let slid = [
        [-0.093, 0.281, 0.],
        [-0.162, 0.469, -0.15],
        [0.24, 0.316, 0.],
        [0.54, 0.214, -0.15],
        [0.978, -0.17, 0.],
    ];
    near(&shown(&e, id), &slid, FIT, "Slide");
    let (mut e, id, n) = at_five("deform.spline.create");
    let size = DVec3::new(1., 2., 3.);
    e.scene.item_mut(n[1]).unwrap().transform.scale = size;
    assert_eq!(
        shown(&e, id),
        FIVE.map(DVec3::from_array),
        "Use Scale is off"
    );
    set(&mut e, id, json!({ "scale": true }));
    let stretched = [
        [-0.25, 0., 0.],
        [-0.25, 0.326, -0.339],
        [0., 0.2, 0.],
        [0.25, 0.324, -0.336],
        [0.8, 0.1, 0.],
    ];
    near(&shown(&e, id), &stretched, FIT, "scaled");
}

/// SPB-27: Align To Spline off rolls about the Curve Axis, so a point that
/// the curve has carried off the axis's direction ends elsewhere.
#[test]
fn align_matters_only_with_a_turned_node() {
    let (mut e, id, n) = at_five("deform.spline.create");
    lift(&mut e, n[1], DVec3::Y * 0.3);
    let bent = shown(&e, id);
    set(&mut e, id, json!({ "twist": true, "align": false }));
    assert_eq!(shown(&e, id), bent);
    turn(&mut e, n[1], DVec3::X * 30.);
    let fixed = shown(&e, id);
    set(&mut e, id, json!({ "align": true }));
    let along = shown(&e, id);
    assert!(fixed[1].distance(along[1]) > 0.01);
    // Turning about X keeps every point's place on X.
    assert!((fixed[1].x - bent[1].x).abs() < 1e-9);
}

/// SPB-40..44: Bezier nodes, as made, moved and with a tangent changed.
#[test]
fn bezier_nodes_give_the_measured_places() {
    const FIT: f64 = 0.01;
    let (mut e, id, n) = at_five("deform.bezier.create");
    assert_eq!(shown(&e, id), FIVE.map(DVec3::from_array));
    lift(&mut e, n[1], DVec3::Y * 0.3);
    let middle = [
        [-0.25, 0.15, 0.],
        [-0.383, 0.299, -0.15],
        [0.003, 0.4, 0.],
        [0.384, 0.298, -0.15],
        [0.8, 0.1, 0.],
    ];
    near(&shown(&e, id), &middle, FIT, "middle");
    // SPB-44: a turned node keeps its tangents.
    turn(&mut e, n[1], DVec3::Z * 70.);
    near(&shown(&e, id), &middle, FIT, "turned");
    turn(&mut e, n[1], DVec3::ZERO);
    lift(&mut e, n[1], DVec3::Y * -0.3);
    lift(&mut e, n[2], DVec3::Y * 0.3);
    let last = [
        [-0.226, 0., 0.],
        [-0.226, 0.2, -0.15],
        [0.017, 0.103, 0.],
        [0.135, 0.315, -0.15],
        [0.8, 0.4, 0.],
    ];
    near(&shown(&e, id), &last, FIT, "last");
    lift(&mut e, n[2], DVec3::Y * -0.3);
    let tangent = |e: &mut Editor, name: &str, value: f64| {
        let line = format!(
            "operandi.rig.userChannelSet item:{} name:{name} value:{value}",
            n[1]
        );
        run(e, &line).unwrap();
    };
    tangent(&mut e, "inTangent.X", -0.1);
    tangent(&mut e, "inTangent.Y", -0.2);
    let bent = [
        [-0.236, -0.072, 0.],
        [-0.181, 0.12, -0.15],
        [-0.089, 0.046, 0.],
        [0.293, 0.264, -0.15],
        [0.8, 0.1, 0.],
    ];
    near(&shown(&e, id), &bent, FIT, "incoming tangent");
    // SPB-43: without Break the outgoing tangent's own value does nothing.
    let now = shown(&e, id);
    tangent(&mut e, "outTangent.Y", 0.4);
    assert_eq!(shown(&e, id), now);
    tangent(&mut e, "break", 1.);
    assert_ne!(shown(&e, id)[3], now[3]);
}

/// SPB-43, ours: dragging either side sets both unless Break is on; one undo
/// step, and Setup mode sets the setup tangents.
#[test]
fn a_dragged_tangent_takes_the_other_side_along() {
    let (mut e, id, n) = at_five("deform.bezier.create");
    let drag = |to| Command::SetNodeTangent {
        item: n[1],
        outgoing: true,
        to,
    };
    let to = DVec3::new(0.1, 0.2, 0.);
    let before = node_tangents::tangents(&e.scene, n[1], false);
    e.dispatch(drag(to)).unwrap();
    assert_eq!(node_tangents::tangents(&e.scene, n[1], false), [-to, to]);
    assert_eq!(node_tangents::tangents(&e.scene, n[1], true), before);
    assert_ne!(shown(&e, id), FIVE.map(DVec3::from_array));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(node_tangents::tangents(&e.scene, n[1], false), before);
    assert!(e.dispatch(drag(DVec3::NAN)).is_err());
    run(&mut e, "operandi.anim.setup on:true").unwrap();
    e.dispatch(drag(to)).unwrap();
    run(&mut e, "operandi.anim.setup on:false").unwrap();
    assert_eq!(node_tangents::tangents(&e.scene, n[1], true), [-to, to]);
    assert_eq!(shown(&e, id), FIVE.map(DVec3::from_array));
}

/// SPB-51: a duplicated node comes right after its original, with the same
/// setup place and tangents; a duplicated mesh with its nodes gets its own.
#[test]
fn a_duplicated_node_joins_the_curve() {
    for command in ["deform.spline.create", "deform.bezier.create"] {
        let (mut e, id, n) = at_five(command);
        lift(&mut e, n[1], DVec3::Y * 0.3);
        e.scene.select_item(Some(n[1]));
        e.dispatch(Command::DuplicateItem).unwrap();
        let copy = e.scene.selection.item.unwrap();
        assert_eq!(nodes(&e, id), [n[0], n[1], copy, n[2]], "{command}");
        let setup = |id| skin::setup_world(&e.scene, id).unwrap();
        assert_eq!(setup(copy), setup(n[1]), "{command}");
        for setup in [true, false] {
            let own = |id| node_tangents::tangents(&e.scene, id, setup);
            assert_eq!(own(copy), own(n[1]), "{command}");
        }
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(nodes(&e, id), n, "{command}");
        e.scene.select_item(Some(id));
        e.scene.selection.also = n.clone().into();
        e.dispatch(Command::DuplicateItem).unwrap();
        let made = e.scene.selected_items();
        assert_eq!(nodes(&e, id), n, "{command}");
        assert_eq!(nodes(&e, made[0]), made[1..], "{command}");
    }
}
