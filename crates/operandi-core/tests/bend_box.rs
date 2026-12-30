//! Bend++ (bend_box.rs, deform_box.rs): fits its box, bends, and behaves
//! like the other Deform tools round Cancel, undo, falloffs, Symmetry and
//! several meshes.
use glam::DVec3;
use operandi_core::*;

/// A 1 x 4 x 1 m column standing on the ground, in Polygon mode.
fn column() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::Y * 2., DVec3::new(1., 4., 1.), 0)
        .unwrap()
        .into();
    e.scene.selection.mode = Mode::Polygon;
    e.history.undo.clear();
    e
}
fn start(e: &mut Editor) -> BendBoxOptions {
    e.dispatch(Command::Activate(Tool::BendBox)).unwrap();
    options(e)
}
fn options(e: &Editor) -> BendBoxOptions {
    e.session.live.as_ref().unwrap().params.bend_box
}
fn set(e: &mut Editor, change: impl FnOnce(&mut BendBoxOptions)) {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    change(&mut p.bend_box);
    e.dispatch(Command::Preview(p)).unwrap();
}
fn vertices(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.clone()
}
fn near(a: DVec3, b: DVec3) {
    assert!((a - b).length() < 1e-9, "{a} is not {b}");
}

#[test]
fn starts_live_with_the_box_round_the_mesh() {
    let mut e = column();
    let before = vertices(&e);
    let o = start(&mut e);
    assert_eq!(e.armed_tool(), None, "no click needed (UIC-77)");
    near(o.area.center, DVec3::Y * 2.);
    near(o.area.size, DVec3::new(1., 4., 1.));
    assert_eq!((o.area.axis, o.strength), (1, 0.));
    assert_eq!(vertices(&e), before);
}

#[test]
fn the_box_follows_the_selection_and_fit_brings_it_back() {
    let mut e = column();
    let top = {
        let mesh = &e.scene.active().unwrap().mesh;
        (0..mesh.vertices.len() as u32)
            .filter(|&v| mesh.vertices[v as usize].y > 3.)
            .collect::<Vec<_>>()
    };
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = top.into();
    let o = start(&mut e);
    near(o.area.center, DVec3::Y * 4.);
    near(o.area.size, DVec3::new(1., 0., 1.));
    set(&mut e, |o| {
        o.area.size.x = 7.;
        o.strength = 20.;
    });
    e.dispatch(Command::FitDeformBox).unwrap();
    assert_eq!(options(&e).area, o.area);
    assert_eq!(options(&e).strength, 20.);
}

#[test]
fn bends_cancels_and_undoes() {
    let mut e = column();
    let before = e.scene.clone();
    start(&mut e);
    set(&mut e, |o| o.strength = 90.);
    let bent = vertices(&e);
    // The bottom stays; the top lands on its side, toward X.
    for (was, now) in before.active().unwrap().mesh.vertices.iter().zip(&bent) {
        if was.y < 1. {
            near(*now, *was);
        } else {
            assert!(now.x > 2., "{now}");
        }
    }
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(e.scene, before);

    start(&mut e);
    set(&mut e, |o| o.strength = 90.);
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(vertices(&e), bent);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(vertices(&e), bent);
}

/// The next use starts from no bend, round the new target, with the
/// options as they were.
#[test]
fn remembers_the_options_but_not_the_amount_or_the_box() {
    let mut e = column();
    let fitted = start(&mut e).area;
    set(&mut e, |o| {
        o.mode = BendMode::Unlimited;
        o.origin = BendOrigin::CenterS;
        o.area.size.y = 9.;
        o.strength = 30.;
    });
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    let o = start(&mut e);
    assert_eq!(
        (o.mode, o.origin),
        (BendMode::Unlimited, BendOrigin::CenterS)
    );
    assert_eq!((o.strength, o.area), (0., fitted));
}

#[test]
fn a_falloff_takes_its_share() {
    let mut e = column();
    let before = vertices(&e);
    start(&mut e);
    set(&mut e, |o| o.strength = 40.);
    let full = vertices(&e);
    e.dispatch(Command::Cancel).unwrap();
    e.dispatch(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff {
            start: DVec3::ZERO,
            end: DVec3::Y * 8.,
            ..Default::default()
        },
    ))))
    .unwrap();
    start(&mut e);
    set(&mut e, |o| o.strength = 40.);
    for ((was, all), now) in before.iter().zip(&full).zip(vertices(&e)) {
        let (whole, part) = (was.distance(*all), was.distance(now));
        if was.y < 1. {
            near(now, *was);
        } else {
            assert!(part > 0.01 && part < whole - 0.01, "{part} of {whole}");
        }
    }
}

#[test]
fn symmetry_bends_the_other_side_as_a_mirror_image() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = Mesh::box_mesh(DVec3::new(2., 2., 0.), DVec3::new(1., 4., 1.), 0).unwrap();
    let other = Mesh::box_mesh(DVec3::new(-2., 2., 0.), DVec3::new(1., 4., 1.), 0).unwrap();
    let first = mesh.vertices.len() as u32;
    mesh.vertices.extend(other.vertices);
    for mut face in other.faces {
        face.vertices.iter_mut().for_each(|v| *v += first);
        mesh.faces.push(face);
    }
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.scene.selection.mode = Mode::Polygon;
    e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
    let o = start(&mut e);
    near(o.area.size, DVec3::new(1., 4., 1.));
    set(&mut e, |o| o.strength = 50.);
    let after = vertices(&e);
    assert!(after.iter().any(|p| (p.x.abs() - 2.).abs() > 0.6));
    for p in &after {
        let twin = DVec3::new(-p.x, p.y, p.z);
        assert!(after.iter().any(|q| q.distance(twin) < 1e-6), "{p}");
    }
}

#[test]
fn needs_points_to_bend() {
    let mut e = Editor::default();
    assert!(e.dispatch(Command::Activate(Tool::BendBox)).is_err());
    let mut e = column();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    let before = e.scene.clone();
    assert!(e.dispatch(Command::Activate(Tool::BendBox)).is_err());
    assert_eq!(e.scene, before);
    assert!(e.dispatch(Command::FitDeformBox).is_err());
}

/// The ordinary Bend is untouched: its own settings, its own start.
#[test]
fn the_old_bend_stays_as_it_was() {
    let mut e = column();
    start(&mut e);
    set(&mut e, |o| o.strength = 60.);
    e.dispatch(Command::Cancel).unwrap();
    e.dispatch(Command::Activate(Tool::Bend)).unwrap();
    let live = e.session.live.as_ref().unwrap();
    assert_eq!((live.tool, live.params.bend.angle), (Tool::Bend, 0.));
}
