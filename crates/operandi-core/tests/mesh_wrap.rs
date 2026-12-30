//! Mesh Wrap (DEFORMERS.md, DFT-15 and DFT-20..29): a closed cage mesh's
//! points bend the mesh inside it.
use crate::mesh_stack_tools::with_base;
use glam::DVec3;
use operandi_core::mesh_stack::OpStatus;
use operandi_core::*;

const WRAP: &str = "deform.meshWrap.item";

fn wrap(e: &mut Editor, cage: u64) -> Result<()> {
    command_line::run_line(e, &format!("deform.wrap.create {cage}"))
        .expect("headless")
        .map(|_| ())
}

fn at(p: [f64; 3]) -> DVec3 {
    DVec3::from_array(p)
}

/// A cube of size 2 whose corner 1, 1, 1 is the first or third point of its
/// three faces, so each face's fold ends there (DFT-23).
fn cage() -> Mesh {
    let mut m = cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap();
    let corner = corner_of(&m);
    for f in &mut m.faces {
        if let Some(k) = f.vertices.iter().position(|&v| v as usize == corner) {
            f.vertices.rotate_left(k);
        }
    }
    m
}

fn corner_of(m: &Mesh) -> usize {
    (m.vertices.iter())
        .position(|p| p.distance(DVec3::ONE) < 1e-9)
        .unwrap()
}

/// A mesh with these points, and `cage` around it; the mesh is selected.
fn scene(points: &[[f64; 3]], cage: Mesh) -> (Editor, u64, u64) {
    let m = Mesh {
        vertices: points.iter().copied().map(at).collect(),
        ..Mesh::default()
    };
    let (mut e, id) = with_base(m);
    e.scene.new_mesh().unwrap();
    let c = e.scene.items.last().unwrap().id;
    e.scene.item_mut(c).unwrap().mesh = cage.into();
    e.scene.select_item(Some(id));
    (e, id, c)
}

fn shown(e: &Editor, item: u64) -> Mesh {
    let s = e.evaluated(evaluate::Purpose::Final);
    s.item(item).unwrap().mesh.open().clone()
}

/// How far each point of `item` moved.
fn shifts(e: &Editor, item: u64) -> Vec<DVec3> {
    let was = e.scene.item(item).unwrap().mesh.open().vertices.clone();
    let now = shown(e, item).vertices;
    now.iter().zip(&was).map(|(a, b)| *a - *b).collect()
}

fn move_points(e: &mut Editor, cage: u64, to: impl Fn(DVec3) -> DVec3) {
    let item = e.scene.item_mut(cage).unwrap();
    let mut m = item.mesh.open().clone();
    m.vertices.iter_mut().for_each(|p| *p = to(*p));
    item.mesh = m.into();
}

const POINTS: [[f64; 3]; 6] = [
    [0., 0., 0.],
    [0.5, 0., 0.],
    [0.6, 0.2, -0.3],
    [0.5, 0.5, 0.5],
    [0.75, 0.75, 0.75],
    [1.05, 0., 0.],
];

/// The measured table: a cube's corner moved 1 m along X.
#[test]
fn a_moved_corner_gives_the_measured_shifts() {
    let (mut e, id, c) = scene(&POINTS, cage());
    wrap(&mut e, c).unwrap();
    assert!(shifts(&e, id).iter().all(|d| *d == DVec3::ZERO));
    move_points(&mut e, c, corner(1.));
    let got = shifts(&e, id);
    for (d, want) in got.iter().zip([0., 0.075, 0.067, 0.375, 0.656, 0.]) {
        assert!((d.x - want).abs() < 6e-4, "{d} isn't {want}");
        assert!(d.y == 0. && d.z == 0.);
    }
}

/// Every cage mesh this wraps with bends the points by `to` of the cage.
fn bent(cage: Mesh, to: impl Fn(DVec3) -> DVec3) -> Vec<DVec3> {
    let (mut e, id, c) = scene(&POINTS, cage);
    wrap(&mut e, c).unwrap();
    move_points(&mut e, c, to);
    shifts(&e, id)
}

/// One corner moved by `x` along X.
fn corner(x: f64) -> impl Fn(DVec3) -> DVec3 {
    move |p| {
        if p.distance(DVec3::ONE) < 1e-9 {
            p + DVec3::X * x
        } else {
            p
        }
    }
}

/// DFT-22: twice the move is twice the shift, and a cage moved, turned and
/// scaled as a whole takes the inside along exactly.
#[test]
fn the_shift_is_even_and_a_whole_move_is_exact() {
    for (a, b) in (bent(cage(), corner(0.3)).iter()).zip(bent(cage(), corner(0.6))) {
        assert!((*a * 2. - b).length() < 1e-9);
    }
    let whole = |p: DVec3| {
        glam::DQuat::from_rotation_y(0.7) * (p * DVec3::new(2., 0.5, 1.2)) + DVec3::new(3., 1., 0.)
    };
    let got = bent(cage(), whole);
    for (d, p) in got.iter().zip(POINTS).take(5) {
        let p = at(p);
        assert!((p + *d - whole(p)).length() < 1e-9, "{p}");
    }
    // Outside the box around the cage nothing moves (DFT-21).
    assert_eq!(got[5], DVec3::ZERO);
}

/// DFT-23: the same cube with its point lists started one later folds the
/// other way. DFT-26: with every face pointing inward nothing changes.
#[test]
fn the_fold_follows_the_point_order_and_inward_faces_are_fine() {
    let one = bent(cage(), corner(1.));
    let mut turned = cage();
    turned
        .faces
        .iter_mut()
        .for_each(|f| f.vertices.rotate_left(1));
    assert!((bent(turned, corner(1.))[1].x - one[1].x).abs() > 0.01);
    let mut inward = cage();
    // The 2nd and 4th point stay the fold when the list is read backward
    // from the same first point.
    inward
        .faces
        .iter_mut()
        .for_each(|f| f.vertices[1..].reverse());
    for (a, b) in one.iter().zip(bent(inward, corner(1.))) {
        assert!((*a - b).length() < 1e-9);
    }
}

/// DFT-21: a point on the cage follows its own place.
#[test]
fn a_point_on_the_cage_goes_with_it() {
    let (mut e, id, c) = scene(&[[1., 1., 1.], [1., 0.5, 0.5], [1., -1., 0.]], cage());
    wrap(&mut e, c).unwrap();
    move_points(&mut e, c, corner(1.));
    let got = shifts(&e, id);
    for (d, want) in got.iter().zip([1., 0.5, 0.]) {
        assert!((d.x - want).abs() < 1e-9, "{d} isn't {want}");
    }
}

/// DFT-25: where the two items stand doesn't matter, before or after.
#[test]
fn the_items_places_do_not_matter() {
    let want = bent(cage(), corner(1.));
    let (mut e, id, c) = scene(&POINTS, cage());
    let turn = |e: &mut Editor, item: u64| {
        let t = &mut e.scene.item_mut(item).unwrap().transform;
        t.translation = DVec3::new(4., 1., -2.);
        t.rotation = DVec3::new(0., 0.5, 0.);
    };
    turn(&mut e, c);
    wrap(&mut e, c).unwrap();
    turn(&mut e, id);
    assert!(shifts(&e, id).iter().all(|d| *d == DVec3::ZERO));
    move_points(&mut e, c, corner(1.));
    for (a, b) in want.iter().zip(shifts(&e, id)) {
        assert!((*a - b).length() < 1e-9);
    }
}

/// The dent of an L is outside the cage: a point there stays (ours, DFT-29).
#[test]
fn a_point_in_a_dent_stays() {
    // An L seen from above, 1 high; the dent is X and Z above 1.
    let ring = [[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]];
    let mut m = Mesh {
        vertices: [0., 1.]
            .into_iter()
            .flat_map(|y| ring.map(|[x, z]| DVec3::new(x, y, z)))
            .collect(),
        ..Mesh::default()
    };
    let mut faces: Vec<Vec<u32>> = vec![(0..6).collect(), (6..12).rev().collect()];
    faces.extend((0..6u32).map(|i| {
        let next = (i + 1) % 6;
        vec![next, i, i + 6, next + 6]
    }));
    m.faces = faces.into_iter().map(face).collect::<Vec<_>>().into();
    let (mut e, id, c) = scene(&[[1.5, 0.5, 1.5], [0.5, 0.5, 0.5], [1.5, 0.5, 0.5]], m);
    wrap(&mut e, c).unwrap();
    move_points(&mut e, c, |p| p + DVec3::Y);
    let got = shifts(&e, id);
    assert_eq!(got[0], DVec3::ZERO);
    assert!((got[1] - DVec3::Y).length() < 1e-9 && (got[2] - DVec3::Y).length() < 1e-9);
}

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices: vertices.into(),
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// An open cage, or one with a polygon facing the other way, is refused
/// with a reason, and one that becomes so bends nothing (ours, DFT-29).
#[test]
fn an_open_or_mixed_cage_says_so() {
    let mut open = cage();
    open.faces.pop();
    let mut mixed = cage();
    mixed.faces[0].vertices.reverse();
    for (m, why) in [(open, "closed"), (mixed, "same way")] {
        let (mut e, id, c) = scene(&POINTS, m.clone());
        // A mixed mesh is refused by every command, for its own reason.
        let said = wrap(&mut e, c).unwrap_err();
        assert!(said.contains(why) || said.contains("winding"), "{said}");
        assert!(e.scene.item(id).unwrap().mesh_stack.is_none());
        e.scene.item_mut(c).unwrap().mesh = cage().into();
        wrap(&mut e, c).unwrap();
        e.scene.item_mut(c).unwrap().mesh = m.into();
        assert!(shifts(&e, id).iter().all(|d| *d == DVec3::ZERO));
        let item = e.scene.item(id).unwrap();
        let status = &e.mesh_stack.current(&e.scene, item).unwrap().statuses[0];
        let OpStatus::Noted(notes) = status else {
            panic!("{status:?}");
        };
        assert!(notes[0].text.contains(why), "{}", notes[0].text);
    }
}

/// One undo step; the step is picked; the mesh itself can't be the cage.
/// The file keeps it.
#[test]
fn the_command_adds_one_step_and_the_file_keeps_it() {
    let (mut e, id, c) = scene(&POINTS, cage());
    assert!(wrap(&mut e, id).unwrap_err().contains("another mesh"));
    assert_eq!(e.wrap_cages().unwrap(), vec![c]);
    wrap(&mut e, c).unwrap();
    let op = &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0];
    assert_eq!(op.kind.type_id(), WRAP);
    assert_eq!(e.meshop_row.unwrap().op, Some(op.id));
    let text = serde_json::to_string(&e.scene).unwrap();
    let back: Scene = serde_json::from_str(&text).unwrap();
    assert_eq!(
        back.item(id).unwrap().mesh_stack,
        e.scene.item(id).unwrap().mesh_stack
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().mesh_stack.is_none());
    // Nothing to be a cage: the button says why.
    let (e, _) = with_base(cage());
    assert!(e.wrap_cages().unwrap_err().contains("second mesh"));
}
