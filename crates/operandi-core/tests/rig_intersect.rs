//! The Intersect node: where a ray meets a mesh item, on the rig.
use glam::DVec3;
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}

fn item(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    e.scene.items.last().unwrap().id
}

/// A box from -1 to 1, a mover above it and an Intersect node looking down
/// from the mover onto the box; the mover's X and Z feed the ray.
fn ground_scene() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let ground = item(&mut e);
    e.scene.item_mut(ground).unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0)
        .unwrap()
        .into();
    let mover = item(&mut e);
    ok(&mut e, "operandi.rig.modifierAdd kind:intersect item:0");
    let node = e.scene.animation.rig.pieces.last().unwrap().id;
    for (from, to) in [
        (format!("item:{ground}.world"), "Mesh"),
        (format!("item:{mover}.pos.X"), "Origin.X"),
        (format!("item:{mover}.pos.Z"), "Origin.Z"),
    ] {
        ok(
            &mut e,
            &format!("operandi.graph.connect from:{from} to:piece:{node}.{to}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.graph.set port:piece:{node}.Origin.Y value:10"),
    );
    (e, ground, mover, node)
}

fn set(e: &mut Editor, item: u64, channel: &str, value: f64) {
    ok(
        e,
        &format!("operandi.channel.setValues channels:{{{item}:{channel}}} values:{value}"),
    );
}

fn read(e: &Editor, id: u64, name: &str) -> f64 {
    let s = e.evaluated(evaluate::Purpose::Final);
    animation::read(&s, &animation::ChannelKey::new(id, name)).unwrap()
}

/// Out, Distance, the point and the normal.
fn all(e: &Editor, node: u64) -> [f64; 8] {
    [
        "out",
        "Distance",
        "Position.X",
        "Position.Y",
        "Position.Z",
        "Normal.X",
        "Normal.Y",
        "Normal.Z",
    ]
    .map(|n| read(e, node, n))
}

fn near(a: &[f64], b: &[f64]) {
    let close = a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
    assert!(close && a.len() == b.len(), "{a:?} isn't {b:?}");
}

#[test]
fn a_ray_gives_the_point_distance_and_normal_it_meets() {
    let (mut e, _, mover, node) = ground_scene();
    set(&mut e, mover, "pos.X", 0.5);
    near(&all(&e, node), &[1., 9., 0.5, 1., 0., 0., 1., 0.]);
    // Beside the box it meets nothing.
    set(&mut e, mover, "pos.X", 5.);
    near(&all(&e, node), &[0.; 8]);
}

#[test]
fn a_moved_scaled_and_turned_mesh_is_met_where_it_stands() {
    let (mut e, ground, _, node) = ground_scene();
    set(&mut e, ground, "pos.Y", 3.);
    set(&mut e, ground, "scl.Y", 2.);
    near(&all(&e, node)[..5], &[1., 5., 0., 5., 0.]);
    // Turned 45 degrees about Z, an edge points up: just beside it the
    // surface faces sideways and up in equal parts.
    let (mut e, ground, mover, node) = ground_scene();
    set(&mut e, ground, "rot.Z", std::f64::consts::FRAC_PI_4);
    set(&mut e, mover, "pos.X", 0.25);
    let half = 0.5_f64.sqrt();
    let top = 2_f64.sqrt() - 0.25;
    near(
        &all(&e, node),
        &[1., 10. - top, 0.25, top, 0., half, half, 0.],
    );
}

#[test]
fn the_outputs_drive_items_and_other_nodes() {
    let (mut e, _, mover, node) = ground_scene();
    let (follower, second) = (item(&mut e), item(&mut e));
    ok(&mut e, "operandi.rig.modifierAdd kind:math item:0");
    let math = e.scene.animation.rig.pieces.last().unwrap().id;
    for (from, to) in [
        (
            format!("piece:{node}.Position.Y"),
            format!("item:{follower}.pos.Y"),
        ),
        (format!("piece:{node}.Distance"), format!("piece:{math}.A")),
        (format!("piece:{math}.out"), format!("item:{second}.pos.Y")),
    ] {
        ok(
            &mut e,
            &format!("operandi.graph.connect from:{from} to:{to}"),
        );
    }
    near(
        &[read(&e, follower, "pos.Y"), read(&e, second, "pos.Y")],
        &[1., 9.],
    );
    let wires = rig_schematic::build(&e.scene).wires;
    for port in ["Position.Y", "Distance"] {
        let from = format!("piece:{node}");
        assert!(
            wires.iter().any(|w| w.from == from && w.from_port == port),
            "no wire from {port}"
        );
    }
    // Saved and opened again, it gives the same.
    let saved = persistence::encode(&e.scene).unwrap();
    let again = Editor {
        scene: persistence::decode(&saved).unwrap(),
        ..Editor::default()
    };
    near(&[read(&again, follower, "pos.Y")], &[1.]);
    // Deleting the node takes the wires from every output with it.
    ok(
        &mut e,
        &format!("operandi.graph.delete nodes:{{piece:{node}}}"),
    );
    near(
        &[read(&e, follower, "pos.Y"), read(&e, second, "pos.Y")],
        &[0., 0.],
    );
    e.dispatch(Command::Undo).unwrap();
    set(&mut e, mover, "pos.X", 0.5);
    near(&[read(&e, follower, "pos.Y")], &[1.]);
}

#[test]
fn a_mesh_something_else_moves_is_met_where_it_goes() {
    let (mut e, ground, mover, node) = ground_scene();
    // Added after the Intersect node, and still worked out before it.
    ok(
        &mut e,
        &format!("operandi.graph.connect from:item:{mover}.pos.Y to:item:{ground}.pos.Y"),
    );
    set(&mut e, mover, "pos.Y", 4.);
    near(&all(&e, node)[..4], &[1., 5., 0., 5.]);
}

#[test]
fn what_makes_no_sense_is_refused() {
    let (mut e, ground, mover, node) = ground_scene();
    let before = e.scene.clone();
    for (from, to, why) in [
        (
            format!("piece:{node}.Position.Y"),
            format!("item:{ground}.pos.Y"),
            "depend on itself",
        ),
        (
            format!("item:{mover}.pos.X"),
            format!("piece:{node}.Mesh"),
            "takes a mesh item",
        ),
        (
            format!("item:{ground}.world"),
            format!("piece:{node}.Origin.X"),
            "Pick one of the item's channels",
        ),
    ] {
        let err = line(
            &mut e,
            &format!("operandi.graph.connect from:{from} to:{to}"),
        )
        .unwrap_err();
        assert!(err.to_string().contains(why), "{from} to {to}: {err}");
        assert_eq!(e.scene, before);
    }
    // No direction, no mesh: no hit, no error.
    ok(
        &mut e,
        &format!("operandi.graph.set port:piece:{node}.Direction.Y value:0"),
    );
    near(&all(&e, node), &[0.; 8]);
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{node} inputs:Mesh="),
    );
    near(&all(&e, node), &[0.; 8]);
}

#[test]
fn a_mesh_whose_parent_something_moves_is_met_where_it_goes() {
    let (mut e, ground, mover, node) = ground_scene();
    let parent = item(&mut e);
    e.scene.item_mut(ground).unwrap().parent = Some(parent);
    // Added after the Intersect node, and still worked out before it.
    ok(
        &mut e,
        &format!("operandi.graph.connect from:item:{mover}.pos.Y to:item:{parent}.pos.Y"),
    );
    set(&mut e, mover, "pos.Y", 3.);
    near(&all(&e, node)[..4], &[1., 6., 0., 4.]);
}
