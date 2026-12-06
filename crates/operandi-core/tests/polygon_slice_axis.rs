//! Polygon Slice's Axis and Vector, and Infinite off seen down the axis
//! (slide/slice parity spec SL-04). Acceptance criteria:
//!
//! 1. Axis defaults to Y and Vector to (0, 1, 0).
//! 2. The plane runs through Start→End and contains Axis: the five
//!    measured cases on a 3 m box give the recorded counts and points.
//! 3. With Infinite off the line's length counts as seen down the axis: a
//!    polygon it crosses completely is split; one it stops inside only
//!    gains points where the cut ends.
//! 4. Changing Axis or Vector turns the current cut.
//! 5. Drop keeps the result; undo restores the box.
use glam::DVec3;
use operandi_core::*;

/// The measured box: 0..3 on every axis.
fn editor() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::splat(1.5), DVec3::splat(3.), 0)
        .unwrap()
        .into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.dispatch(Command::Activate(Tool::PolygonSlice)).unwrap();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

/// The measured line: Start (0.5, −1, 1.5), End (2.5, 4, 1.5).
const START: DVec3 = DVec3::new(0.5, -1., 1.5);
const END: DVec3 = DVec3::new(2.5, 4., 1.5);

/// Slice the box with the measured line under `axis` (and `vector`).
fn sliced(axis: PlaneSliceAxis, vector: DVec3) -> Editor {
    let mut e = editor();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    let o = &mut p.slice.polygon_slice;
    o.start = START;
    o.end = END;
    o.set_axis(axis, vector);
    o.cuts = vec![PlaneCut {
        start: START,
        end: END,
        up: o.axis_direction(),
    }];
    e.dispatch(Command::Preview(p)).unwrap();
    e
}

fn counts(e: &Editor) -> (usize, usize) {
    (mesh(e).vertices.len(), mesh(e).faces.len())
}

fn assert_has(e: &Editor, points: &[[f64; 3]]) {
    for p in points {
        let p = DVec3::from_array(*p);
        assert!(
            mesh(e).vertices.iter().any(|v| v.distance(p) < 1e-9),
            "missing point {p}"
        );
    }
}

#[test]
fn axis_and_vector_defaults() {
    let o = PolygonSlice::default();
    assert_eq!((o.axis, o.vector), (PlaneSliceAxis::Y, DVec3::Y));
    assert_eq!(o.axis_direction(), DVec3::Y);
}

#[test]
fn axis_y_stops_inside_and_adds_points_only() {
    let e = sliced(PlaneSliceAxis::Y, DVec3::Y);
    assert_eq!(counts(&e), (12, 6));
    assert_has(
        &e,
        &[
            [0.5, 0., 1.5],
            [2.5, 0., 1.5],
            [0.5, 3., 1.5],
            [2.5, 3., 1.5],
        ],
    );
    assert!(mesh(&e).validate().is_ok());
}

#[test]
fn axis_z_follows_the_line_in_xy() {
    let e = sliced(PlaneSliceAxis::Z, DVec3::Y);
    assert_eq!(counts(&e), (12, 10));
    assert_has(
        &e,
        &[[0.9, 0., 0.], [2.1, 3., 0.], [0.9, 0., 3.], [2.1, 3., 3.]],
    );
    // Custom (0, 0, 1) is the same plane.
    let c = sliced(PlaneSliceAxis::Custom, DVec3::Z);
    assert_eq!(counts(&c), (12, 10));
    assert_has(&c, &[[0.9, 0., 0.], [2.1, 3., 3.]]);
}

#[test]
fn axis_x_cuts_round_the_box() {
    let e = sliced(PlaneSliceAxis::X, DVec3::Y);
    assert_eq!(counts(&e), (12, 10));
    assert_has(
        &e,
        &[[0., 0., 1.5], [3., 0., 1.5], [0., 3., 1.5], [3., 3., 1.5]],
    );
}

#[test]
fn custom_vector_slants_the_plane() {
    let e = sliced(PlaneSliceAxis::Custom, DVec3::new(1., 0., 1.));
    assert_eq!(counts(&e), (14, 12));
    assert_has(
        &e,
        &[
            [0.6, 3., 0.],
            [0., 1.5, 0.],
            [3., 1.5, 3.],
            [2.4, 0., 3.],
            [0., 0., 0.6],
            [3., 3., 2.4],
        ],
    );
}

#[test]
fn changing_axis_turns_the_current_cut() {
    let mut o = PolygonSlice {
        cuts: vec![PlaneCut {
            start: START,
            end: END,
            up: DVec3::Y,
        }],
        ..Default::default()
    };
    o.set_axis(PlaneSliceAxis::Z, o.vector);
    assert_eq!(o.cuts[0].up, DVec3::Z);
    o.set_axis(PlaneSliceAxis::Custom, DVec3::new(1., 0., 1.));
    assert_eq!(o.cuts[0].up, DVec3::new(1., 0., 1.));
    assert_eq!(PlaneSliceAxis::of(DVec3::NEG_X), PlaneSliceAxis::X);
    assert_eq!(PlaneSliceAxis::of(DVec3::ONE), PlaneSliceAxis::Custom);
}

#[test]
fn drop_keeps_the_cut_and_undo_restores_the_box() {
    let mut e = sliced(PlaneSliceAxis::Z, DVec3::Y);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(counts(&e), (12, 10));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(counts(&e), (8, 6));
}
