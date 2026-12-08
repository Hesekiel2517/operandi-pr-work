//! Action Center rewrite, step 7: the placement press (C-AUTO's and
//! C-SCREEN's "Viewport press off the handle"), the one rule the left and
//! the right press share. RBQ-1: in a view without perspective the placed
//! centre keeps the selection's depth, not its own. RBQ-2: in a
//! Perspective view Automatic's main axis becomes the axis of its frame
//! that points most along the view (ACR-Q46). RBQ-3: Automatic's placed
//! centre is stored on a 5 mm step unless a snap put it somewhere;
//! Screen's is exact (ACR-Q47).
use glam::{DMat3, DVec3, dvec3};
use operandi_core::*;

fn quad(v: [u32; 4]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// One quad standing in z = 3, 2 m wide and 4 m tall: its box middle is
/// (1, 2, 3).
fn wall() -> Mesh {
    Mesh {
        vertices: vec![
            dvec3(0., 0., 3.),
            dvec3(2., 0., 3.),
            dvec3(2., 4., 3.),
            dvec3(0., 4., 3.),
        ],
        faces: vec![quad([0, 1, 2, 3])].into(),
        ..Default::default()
    }
}
const WALL_MIDDLE: DVec3 = dvec3(1., 2., 3.);

const AUTOMATIC: ActionContext = ActionContext {
    center: CenterMode::Automatic,
    axis: AxisOrientation::World,
};
const NONE: ActionContext = ActionContext {
    center: CenterMode::None,
    axis: AxisOrientation::World,
};

fn screen() -> ActionContext {
    ActionContext {
        center: CenterMode::Screen(PickedPoint::new(WALL_MIDDLE)),
        axis: AxisOrientation::Screen(PickedFrame::WORLD),
    }
}

/// The wall selected, `context` in force and `tool` on.
fn editor(context: ActionContext, tool: Tool) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = wall().into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::ActionContext(context)).unwrap();
    e.dispatch(Command::Activate(tool)).unwrap();
    e
}

/// A Front view (looking down −Z) pressed at world (x, y).
fn front(x: f64, y: f64) -> PressView {
    PressView {
        origin: dvec3(x, y, 50.),
        direction: -DVec3::Z,
        forward: -DVec3::Z,
        orthographic: true,
    }
}
/// The plane a Front view draws on: XY through the origin.
const FRONT_PLANE: PressPlane = PressPlane {
    normal: 2,
    height: 0.,
};
/// The ground, which a Perspective view draws on.
const GROUND: PressPlane = PressPlane {
    normal: 1,
    height: 0.,
};

/// A Perspective view from `eye` looking along `forward`, pressed in the
/// middle of the view.
fn perspective(eye: DVec3, forward: DVec3) -> PressView {
    PressView {
        origin: eye,
        direction: forward.normalize(),
        forward: forward.normalize(),
        orthographic: false,
    }
}

fn close(a: DVec3, b: DVec3, what: &str) {
    assert!(a.abs_diff_eq(b, 1e-9), "{what}: {a} != {b}");
}

/// RBQ-1: a centre that was put somewhere else in depth (here 9 m nearer
/// the viewer, as a snap or a press in another view leaves it) comes back
/// to the selection's depth on the next press in a view without
/// perspective. The two coordinates across the view come from the press.
#[test]
fn rbq1_an_orthographic_press_keeps_the_selections_depth() {
    for context in [AUTOMATIC, NONE, screen()] {
        let mut e = editor(context, Tool::Rotate);
        assert_eq!(e.selection_centre(), Some(WALL_MIDDLE));
        let off_in_depth = dvec3(5., 5., 12.);
        e.dispatch(Command::SetActionCenter(off_in_depth)).unwrap();
        assert_eq!(e.handle_frame().unwrap().center, off_in_depth);
        // The selection's own centre is still where the selection is.
        assert_eq!(e.selection_centre(), Some(WALL_MIDDLE), "{context:?}");

        let view = front(-4., 7.);
        let from = view.depth_from(e.selection_centre().unwrap(), off_in_depth);
        let point = view.point(FRONT_PLANE, from).unwrap();
        close(point, dvec3(-4., 7., 3.), "the selection's depth");
    }
}

/// RBQ-1 leaves a Perspective view alone: the press lands on the ground
/// and keeps the height of the centre in force (the rule sheet's C-AUTO).
#[test]
fn rbq1_a_perspective_press_keeps_the_current_centres_height() {
    let view = perspective(dvec3(0., 10., 10.), dvec3(0., -1., -1.));
    let current = dvec3(5., 7.5, 12.);
    let from = view.depth_from(WALL_MIDDLE, current);
    assert_eq!(from, current);
    close(
        view.point(GROUND, from).unwrap(),
        dvec3(0., 7.5, 0.),
        "ground X and Z, the current centre's height",
    );
}

/// RBQ-1 in the views that see their work plane edge-on or not at all:
/// the press lands at the reference centre's depth along the view.
#[test]
fn rbq1_a_press_that_misses_the_plane_uses_the_same_reference() {
    // A Front view while the work plane is the ground.
    let view = front(-4., 7.);
    let from = view.depth_from(WALL_MIDDLE, dvec3(5., 5., 12.));
    close(
        view.point(GROUND, from).unwrap(),
        dvec3(-4., 7., 3.),
        "the selection's depth along the view",
    );
}

/// RBQ-1 follows what the tool has done so far: the selection's centre is
/// read from the scene as it now is.
#[test]
fn rbq1_the_selections_centre_follows_a_live_move() {
    let mut e = editor(AUTOMATIC, Tool::Move);
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = dvec3(0., 0., 2.);
    e.dispatch(Command::Preview(p)).unwrap();
    close(
        e.selection_centre().unwrap(),
        WALL_MIDDLE + dvec3(0., 0., 2.),
        "moved with the selection",
    );
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.selection_centre(), None, "no live tool");
}

/// RBQ-2: the main axis is the axis of the frame that points most along
/// the view, whichever way it points.
#[test]
fn rbq2_the_main_axis_points_most_along_a_perspective_view() {
    let world = DMat3::IDENTITY;
    let from = |forward: DVec3| perspective(DVec3::ZERO, forward).main_axis(world);
    assert_eq!(from(dvec3(0.2, -0.3, -1.)), Some(2), "looking along Z");
    assert_eq!(from(dvec3(0.2, -1., -0.3)), Some(1), "looking down");
    assert_eq!(from(dvec3(-1., -0.3, 0.2)), Some(0), "looking along X");
    assert_eq!(from(dvec3(1., 0.3, -0.2)), Some(0), "the other way too");
    // The work plane set upright (YZ): its axes, by their own names.
    let yz = AxisOrientation::Workplane(1).basis().unwrap();
    let axis = perspective(DVec3::ZERO, dvec3(-1., -0.3, 0.2))
        .main_axis(yz)
        .unwrap();
    assert!(
        yz.col(axis).dot(DVec3::X).abs() > 0.99,
        "the plane's normal"
    );
    assert_eq!(axis, 1, "which that frame carries on Y");
    // A view without perspective leaves the main axis alone.
    assert_eq!(front(0., 0.).main_axis(world), None);
}

/// RBQ-2: the press's main axis is stored for Automatic only, lasts as
/// long as the placed centre and goes with it.
#[test]
fn rbq2_the_main_axis_is_automatics_and_goes_with_the_placed_centre() {
    let mut e = editor(AUTOMATIC, Tool::Rotate);
    assert_eq!(e.main_axis(), None, "nothing placed yet");
    e.dispatch(Command::SetActionCenter(dvec3(4., 0., 1.)))
        .unwrap();
    e.dispatch(Command::SetActionMainAxis(2)).unwrap();
    assert_eq!(e.main_axis(), Some(2));
    // The frame is still the World's: the main axis is a choice among its
    // axes, not a turn of it (ACR-Q46).
    assert_eq!(e.handle_frame().unwrap().basis, DMat3::IDENTITY);
    assert!(e.dispatch(Command::SetActionMainAxis(3)).is_err());
    assert_eq!(e.main_axis(), Some(2), "a refused axis changes nothing");

    // Putting the centre back takes the main axis with it.
    e.dispatch(Command::ResetActionCenter).unwrap();
    assert_eq!(e.main_axis(), None);

    // So does another Action Center.
    e.dispatch(Command::SetActionMainAxis(0)).unwrap();
    e.dispatch(Command::ActionContext(NONE)).unwrap();
    assert_eq!(e.main_axis(), None);
    e.dispatch(Command::ActionContext(AUTOMATIC)).unwrap();
    assert_eq!(e.main_axis(), None, "not brought back");

    // None, Screen and Automatic with other axes have no main axis.
    for context in [
        NONE,
        screen(),
        ActionContext {
            center: CenterMode::Automatic,
            axis: AxisOrientation::Origin,
        },
    ] {
        let mut e = editor(context, Tool::Rotate);
        assert!(!context.has_main_axis());
        assert!(e.dispatch(Command::SetActionMainAxis(1)).is_err());
        assert_eq!(e.main_axis(), None);
    }
}

/// RBQ-2 changes no geometry and no undo step: it is tool context, like
/// the placed centre.
#[test]
fn rbq2_setting_the_main_axis_leaves_the_scene_and_history_alone() {
    let mut e = editor(AUTOMATIC, Tool::Scale);
    let (scene, steps) = (e.scene.clone(), e.history.undo.len());
    e.dispatch(Command::SetActionMainAxis(1)).unwrap();
    assert_eq!(e.scene, scene);
    assert_eq!(e.history.undo.len(), steps);
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, scene);
    assert!(
        e.dispatch(Command::SetActionMainAxis(1)).is_err(),
        "no live tool"
    );
}

/// RBQ-3: Automatic and None store a placed centre on the 5 mm step, each
/// coordinate to its nearest multiple; Screen stores it exactly.
#[test]
fn rbq3_automatic_stores_on_the_five_millimetre_step_and_screen_exactly() {
    assert_eq!(PLACED_CENTRE_STEP, 0.005);
    let landed = dvec3(1.2345, -0.0024, 2.9976);
    for context in [AUTOMATIC, NONE] {
        close(
            context.stored_press(landed, None),
            dvec3(1.235, 0., 3.),
            "on the step",
        );
    }
    assert_eq!(screen().stored_press(landed, None), landed, "Screen: exact");
    // Already on the step: unchanged, and stepping twice changes nothing.
    let on = on_placed_step(landed);
    close(on_placed_step(on), on, "stable");
    close(
        on_placed_step(dvec3(-5., 13., 0.)),
        dvec3(-5., 13., 0.),
        "whole",
    );
}

/// RBQ-3 with snapping (ACR-Q47, provisional): a real snap hit wins and
/// is stored exactly as it is, off the 5 mm step.
#[test]
fn rbq3_a_snap_hit_wins_over_the_step() {
    let landed = dvec3(1.2345, -0.0024, 2.9976);
    let corner = dvec3(1.2337, 0.0011, 3.0002);
    for context in [AUTOMATIC, NONE] {
        assert_eq!(context.stored_press(landed, Some(corner)), corner);
    }
}

/// RBQ-3: the stored centre is what the tool pivots about, and a typed
/// centre (`SetActionCenter` from a field or a script) is not stepped.
#[test]
fn rbq3_the_stepped_centre_is_the_pivot_and_a_typed_one_stays_exact() {
    let mut e = editor(AUTOMATIC, Tool::Rotate);
    let stored = AUTOMATIC.stored_press(dvec3(0.4012, 2.0049, 3.), None);
    e.dispatch(Command::SetActionCenter(stored)).unwrap();
    close(
        e.handle_frame().unwrap().center,
        dvec3(0.4, 2.005, 3.),
        "the pivot",
    );
    let typed = dvec3(0.4012, 2.0049, 3.);
    e.dispatch(Command::SetActionCenter(typed)).unwrap();
    assert_eq!(e.handle_frame().unwrap().center, typed);
}
