//! The World and Local buttons on polygons, edges and points
//! (WORLD-LOCAL.md, WLT-30..46).
use glam::{DVec3, dvec3};
use operandi_core::*;

const WORLD: ActionContext = ActionContext::WORLD_AXIS;
const LOCAL: ActionContext = ActionContext::LOCAL_AXIS;

fn face(v: [u32; 4]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// Two loose rectangles: one facing up and longer along Z, one facing the
/// front and longer along X.
fn mesh() -> Mesh {
    let mut mesh = Mesh::default();
    mesh.vertices.extend([
        dvec3(2.5, 0., -1.),
        dvec3(2.5, 0., 1.),
        dvec3(3.5, 0., 1.),
        dvec3(3.5, 0., -1.),
        dvec3(-1., 4., 0.),
        dvec3(1., 4., 0.),
        dvec3(1., 5., 0.),
        dvec3(-1., 5., 0.),
    ]);
    mesh.faces.push(face([0, 1, 2, 3]));
    mesh.faces.push(face([4, 5, 6, 7]));
    mesh
}

fn add(e: &mut Editor, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = mesh().into();
    item.transform.translation = at;
    let id = item.id;
    e.synchronize_identities().unwrap();
    id
}

fn editor(context: ActionContext, faces: &[u32]) -> Editor {
    let mut e = Editor::default();
    add(&mut e, dvec3(10., 0., 0.));
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.dispatch(Command::ActionContext(context)).unwrap();
    e.scene.selection.faces = faces.to_vec().into();
    e
}

/// The mesh's points after `tool` with `value`, and the handle's frame.
fn apply(e: &mut Editor, tool: Tool, value: DVec3) -> (Vec<DVec3>, ActionFrame) {
    e.dispatch(Command::Activate(tool)).unwrap();
    let handle = e.live_pivots().unwrap().unwrap().handle;
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = value;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let points = e.scene.active().unwrap().mesh.vertices.to_vec();
    e.dispatch(Command::Undo).unwrap();
    (points, handle)
}

#[track_caller]
fn near(got: DVec3, want: DVec3) {
    assert!(got.abs_diff_eq(want, 1e-6), "{got} is not {want}");
}

/// `points` are the start points, each taken through `edit` of its piece.
#[track_caller]
fn moved(points: &[DVec3], up: impl Fn(DVec3) -> DVec3, front: impl Fn(DVec3) -> DVec3) {
    for (i, (&got, &from)) in points.iter().zip(&mesh().vertices).enumerate() {
        near(got, if i < 4 { up(from) } else { front(from) });
    }
}

/// WLT-30, WLT-32: World turns and scales everything picked about the
/// item's center, not the middle of the polygons or of the world.
#[test]
fn world_works_about_the_items_center() {
    let mut e = editor(WORLD, &[0, 1]);
    let turn = |p: DVec3| dvec3(p.z, p.y, -p.x);
    let (points, handle) = apply(&mut e, Tool::Rotate, dvec3(0., 90., 0.));
    near(handle.center, dvec3(10., 0., 0.));
    near(handle.basis.x_axis, DVec3::X);
    moved(&points, turn, turn);
    let grow = |p: DVec3| p * dvec3(2., 1., 1.);
    let (points, _) = apply(&mut e, Tool::Scale, dvec3(2., 1., 1.));
    moved(&points, grow, grow);
}

/// WLT-33: Z is the polygon's normal and X its longer direction.
#[test]
fn local_takes_a_polygons_own_axes_at_the_items_center() {
    for tool in [Tool::Move, Tool::Rotate, Tool::Scale] {
        let mut e = editor(LOCAL, &[0]);
        let neutral = if tool == Tool::Scale {
            DVec3::ONE
        } else {
            DVec3::ZERO
        };
        let (_, handle) = apply(&mut e, tool, neutral);
        near(handle.center, dvec3(10., 0., 0.));
        near(handle.basis.x_axis, DVec3::Z);
        near(handle.basis.z_axis, DVec3::Y);
    }
}

/// WLT-36: Y runs along an edge, Z is its polygons' normal.
#[test]
fn local_takes_an_edges_own_axes() {
    let mut e = editor(LOCAL, &[]);
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![(0, 1)].into();
    let (_, handle) = apply(&mut e, Tool::Move, DVec3::ZERO);
    near(handle.center, dvec3(10., 0., 0.));
    near(handle.basis.y_axis, DVec3::Z);
    near(handle.basis.z_axis, DVec3::Y);
}

/// WLT-41..43: each piece along its own axes, all from the item's center.
#[test]
fn local_moves_turns_and_scales_each_piece_its_own_way() {
    let mut e = editor(LOCAL, &[0, 1]);
    let (points, _) = apply(&mut e, Tool::Move, dvec3(0.5, 0., 0.));
    moved(&points, |p| p + DVec3::Z * 0.5, |p| p + DVec3::X * 0.5);
    let (points, _) = apply(&mut e, Tool::Rotate, dvec3(0., 0., 90.));
    moved(
        &points,
        |p| dvec3(p.z, p.y, -p.x),
        |p| dvec3(-p.y, p.x, p.z),
    );
    let (points, _) = apply(&mut e, Tool::Scale, dvec3(1., 2., 1.));
    moved(
        &points,
        |p| p * dvec3(2., 1., 1.),
        |p| p * dvec3(1., 2., 1.),
    );
}

/// WLT-45, WLT-46: with several meshes, one center, that of the mesh
/// selected first as an item, whichever polygon was picked last.
#[test]
fn several_meshes_share_the_first_selected_ones_center() {
    let mut e = Editor::default();
    let ids = [add(&mut e, DVec3::X * 10.), add(&mut e, DVec3::Y * 20.)];
    for (first, last) in [(0, 1), (1, 0)] {
        e.dispatch(Command::Mode(Mode::Item)).unwrap();
        e.dispatch(Command::SelectItem(Some(ids[first]))).unwrap();
        e.scene.toggle_item(ids[last]);
        assert_eq!(e.scene.picked_items(), [ids[first], ids[last]]);
        e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
        e.dispatch(Command::ActionContext(WORLD)).unwrap();
        e.dispatch(Command::Activate(Tool::Move)).unwrap();
        let handle = e.live_pivots().unwrap().unwrap().handle;
        e.dispatch(Command::Cancel).unwrap();
        near(handle.center, [DVec3::X * 10., DVec3::Y * 20.][first]);
    }
}
