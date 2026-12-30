//! Set Position and Set Rotation on items (SET.md, measured 2026-12-30).
use glam::{DMat3, DMat4, DVec3, EulerRot};
use operandi_core::*;

/// The measured setup: a parent turned 30 degrees about Y and scaled 2, a
/// child at 1, 0, 0 turned 20 about Z, in ZXY order.
fn scene() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let parent = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    let child = e.scene.active().unwrap().id;
    let p = &mut e.scene.item_mut(parent).unwrap().transform;
    p.rotation = DVec3::Y * 30f64.to_radians();
    p.scale = DVec3::splat(2.);
    let c = e.scene.item_mut(child).unwrap();
    c.parent = Some(parent);
    c.transform.translation = DVec3::X;
    c.transform.set_rotation_order(RotationOrder::Zxy);
    c.transform.rotation = DVec3::Z * 20f64.to_radians();
    e.dispatch(Command::SelectItem(Some(child))).unwrap();
    (e, parent, child)
}
fn run(e: &mut Editor, what: &str, mode: &str, v: [f64; 3]) {
    let [x, y, z] = v;
    let line = format!("operandi.transform.set{what} mode:{mode} x:{x} y:{y} z:{z}");
    command_line::run_line(e, &line)
        .expect("a command")
        .unwrap();
}
fn turn(e: &mut Editor, mode: &str, degrees: [f64; 3]) {
    run(e, "Rotation", mode, degrees.map(f64::to_radians));
}
#[track_caller]
fn near(got: DVec3, want: [f64; 3], slack: f64) {
    let want = DVec3::from_array(want);
    assert!(got.abs_diff_eq(want, slack), "{got} should be {want}");
}
fn channels(e: &Editor, id: u64) -> (DVec3, DVec3) {
    let t = &e.scene.item(id).unwrap().transform;
    let degrees = t.rotation.to_array().map(f64::to_degrees);
    (t.translation, DVec3::from_array(degrees))
}
fn place(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}
const P: [f64; 3] = [0.5, 0.25, -0.1];

/// SET-03, SET-04: both position rows of the table.
#[test]
fn position() {
    let (mut e, _, child) = scene();
    run(&mut e, "Position", "local", P);
    near(channels(&e, child).0, P, 1e-12);
    near(place(&e, child), [0.766, 0.5, -0.673], 1e-3);
    // Again: the same place, so it isn't an offset, and not an undo step.
    let steps = e.history.undo.len();
    run(&mut e, "Position", "local", P);
    near(channels(&e, child).0, P, 1e-12);
    assert_eq!(e.history.undo.len(), steps);
    run(&mut e, "Position", "world", P);
    near(channels(&e, child).0, [0.2415, 0.125, 0.0817], 1e-4);
    near(place(&e, child), P, 1e-12);
    e.dispatch(Command::Undo).unwrap();
    near(channels(&e, child).0, P, 1e-12);
}

/// SET-04, SET-05: the rotation rows. Local writes what was typed (ours).
#[test]
fn rotation() {
    let (mut e, _, child) = scene();
    turn(&mut e, "local", [0., 0., 30.]);
    near(channels(&e, child).1, [0., 0., 30.], 1e-9);
    turn(&mut e, "world", [0., 0., 30.]);
    near(channels(&e, child).1, [0., -30., 30.], 1e-6);
    turn(&mut e, "world", [10., 20., 30.]);
    near(channels(&e, child).1, [-1.033, -7.754, 28.029], 1e-3);
    turn(&mut e, "local", [10., 20., 30.]);
    near(channels(&e, child).1, [10., 20., 30.], 1e-9);
    near(e.scene.item(child).unwrap().transform.scale, [1.; 3], 1e-12);
}

/// The center and pivot rows start from one set to this, Local.
const START: [f64; 3] = [0.1, 0.2, 0.3];

/// SET-22, SET-23, SET-21: on a center Local adds, World writes, and the mesh
/// stays where it is.
#[test]
fn centers() {
    let start = || {
        let (mut e, _, child) = scene();
        e.scene.item_mut(child).unwrap().mesh.vertices = vec![DVec3::ONE].into();
        e.dispatch(Command::Mode(Mode::Center)).unwrap();
        let mesh = |e: &Editor| {
            let at = e.scene.item(child).unwrap().mesh.vertices[0];
            e.scene.world_matrix(child).unwrap().transform_point3(at)
        };
        let was = mesh(&e);
        run(&mut e, "Position", "local", START);
        near(place(&e, child), [2.076, 0.444, -0.506], 1e-3);
        near(mesh(&e), was.to_array(), 1e-9);
        (e, child)
    };
    for (what, mode, typed, position, turned) in [
        ("Position", "local", P, Some([1.4099, 0.6281, 0.2]), None),
        ("Position", "world", P, Some([0.2415, 0.125, 0.0817]), None),
        (
            "Rotation",
            "local",
            [0., 0., 30.],
            None,
            Some([0., 0., 50.]),
        ),
        (
            "Rotation",
            "world",
            [0., 0., 30.],
            None,
            Some([0., -30., 30.]),
        ),
        (
            "Rotation",
            "local",
            [10., 20., 30.],
            None,
            Some([-8.4186, 20.6915, 46.6928]),
        ),
        (
            "Rotation",
            "world",
            [10., 20., 30.],
            None,
            Some([-1.033, -7.754, 28.0293]),
        ),
    ] {
        let (mut e, child) = start();
        if what == "Position" {
            run(&mut e, what, mode, typed);
        } else {
            turn(&mut e, mode, typed);
        }
        let (at, angles) = channels(&e, child);
        if let Some(want) = position {
            near(at, want, 1e-4);
        }
        if let Some(want) = turned {
            near(angles, want, 1e-3);
        }
    }
}

/// SET-24, SET-25, SET-21: on a pivot both write; the item's channels stay.
#[test]
fn pivots() {
    let start = || {
        let (mut e, _, child) = scene();
        e.dispatch(Command::Mode(Mode::Pivot)).unwrap();
        run(&mut e, "Position", "local", START);
        (e, child)
    };
    let pivot = |e: &Editor, id| e.scene.item_frame(id, Mode::Pivot).unwrap();
    let (mut e, child) = start();
    let was = channels(&e, child);
    near(
        pivot(&e, child).w_axis.truncate(),
        [2.076, 0.444, -0.506],
        1e-3,
    );
    run(&mut e, "Position", "local", P);
    near(
        pivot(&e, child).w_axis.truncate(),
        [2.298, 0.812, -1.558],
        1e-3,
    );
    run(&mut e, "Position", "world", P);
    near(pivot(&e, child).w_axis.truncate(), P, 1e-9);
    let parent_turn = DMat3::from_rotation_y(30f64.to_radians());
    let typed = [10., 20., 30.];
    let xyz = {
        let [x, y, z] = typed.map(f64::to_radians);
        DMat3::from_euler(EulerRot::ZYX, z, y, x)
    };
    let axes = |e: &Editor| DMat3::from_mat4(pivot(e, child));
    for _ in 0..2 {
        // Written, not added: the second time changes nothing.
        turn(&mut e, "local", typed);
        assert!(axes(&e).abs_diff_eq(parent_turn * xyz, 1e-9));
    }
    turn(&mut e, "world", typed);
    assert!(axes(&e).abs_diff_eq(xyz, 1e-9));
    assert_eq!(channels(&e, child), was);
}

/// SET-26: Position on an item with a moved pivot places its center.
#[test]
fn a_moved_pivot_goes_along() {
    for (mode, want) in [("local", P), ("world", [0.2415, 0.125, 0.0817])] {
        let (mut e, _, child) = scene();
        e.dispatch(Command::Mode(Mode::Pivot)).unwrap();
        run(&mut e, "Position", "local", START);
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        run(&mut e, "Position", mode, P);
        near(channels(&e, child).0, want, 1e-4);
    }
}

/// SET-02: a field left out counts as 0; Local is the start.
#[test]
fn a_field_left_out_is_zero() {
    let (mut e, _, child) = scene();
    command_line::run_line(&mut e, "operandi.transform.setPosition y:3")
        .unwrap()
        .unwrap();
    near(channels(&e, child).0, [0., 3., 0.], 1e-12);
}

/// SET-07: parent and child both reach the typed place in World.
#[test]
fn several_items_each_get_the_value() {
    let (mut e, parent, child) = scene();
    e.dispatch(Command::ToggleItemSelection(parent)).unwrap();
    run(&mut e, "Position", "world", P);
    near(place(&e, parent), P, 1e-12);
    near(place(&e, child), P, 1e-12);
    turn(&mut e, "world", [10., 20., 30.]);
    let turned = |id| {
        let m = e.scene.world_matrix(id).unwrap();
        DMat3::from_cols_array_2d(
            &DMat3::from_mat4(m)
                .to_cols_array_2d()
                .map(|c| DVec3::from_array(c).normalize().to_array()),
        )
    };
    assert!(turned(parent).abs_diff_eq(turned(child), 1e-9));
    let want = DMat4::from_euler(
        EulerRot::ZYX,
        30f64.to_radians(),
        20f64.to_radians(),
        10f64.to_radians(),
    );
    assert!(turned(child).abs_diff_eq(DMat3::from_mat4(want), 1e-9));
}

/// SET-08: Polygons mode still sets the item; nothing selected refuses.
#[test]
fn polygons_mode_sets_the_item() {
    let (mut e, _, child) = scene();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    run(&mut e, "Position", "local", P);
    near(channels(&e, child).0, P, 1e-12);
    assert_eq!(e.scene.selection.mode, Mode::Polygon);
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItem(None)).unwrap();
    let line = "operandi.transform.setPosition x:1";
    assert!(command_line::run_line(&mut e, line).unwrap().is_err());
}
