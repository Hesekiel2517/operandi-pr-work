//! The World and Local buttons in Items mode, against the measured numbers
//! (WORLD-LOCAL.md, WLT-10..24).
use glam::{DVec3, dvec3};
use operandi_core::*;

const WORLD: ActionContext = ActionContext {
    center: CenterMode::LastItem,
    axis: AxisOrientation::Origin,
};
const LOCAL: ActionContext = ActionContext {
    center: CenterMode::Local,
    axis: AxisOrientation::Local,
};
/// The table's numbers have this many digits.
const NEAR: f64 = 0.006;

struct Rig {
    e: Editor,
    c: u64,
    d: u64,
}

fn item(e: &mut Editor, at: DVec3, turned: DVec3, scale: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    let t = &mut e.scene.item_mut(id).unwrap().transform;
    t.translation = at;
    t.rotation = turned.map(f64::to_radians);
    t.scale = DVec3::splat(scale);
    // The reference's own order, which its angles are in.
    t.zxy = true;
    id
}

/// The file's test scene: C under a parent turned 30° about Y and twice the
/// size, and D on its own.
fn rig(context: ActionContext) -> Rig {
    let mut e = Editor::default();
    let parent = item(&mut e, DVec3::ZERO, dvec3(0., 30., 0.), 2.);
    let c = item(&mut e, DVec3::X, dvec3(0., 0., 20.), 1.);
    let d = item(&mut e, dvec3(3., 1., 0.), dvec3(0., 0., 45.), 1.);
    e.scene.set_parent(c, Some(parent), false).unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::ActionContext(context)).unwrap();
    let r = Rig { e, c, d };
    near(place(&r, c), dvec3(1.732, 0., -1.));
    r
}

fn place(r: &Rig, id: u64) -> DVec3 {
    r.e.scene.world_matrix(id).unwrap().w_axis.truncate()
}
fn turned(r: &Rig, id: u64) -> DVec3 {
    let t = &r.e.scene.item(id).unwrap().transform;
    t.rotation.map(f64::to_degrees)
}
#[track_caller]
fn near(got: DVec3, want: DVec3) {
    assert!(got.abs_diff_eq(want, NEAR), "{got} is not {want}");
}

/// `tool` with `value` on the selected `items`, the first of them last
/// picked; one undo step.
fn apply(r: &mut Rig, items: &[u64], tool: Tool, value: DVec3) {
    let ids = items.to_vec();
    r.e.dispatch(Command::SelectItems(ids)).unwrap();
    assert_eq!(r.e.scene.selection.item, Some(items[0]));
    r.e.dispatch(Command::Activate(tool)).unwrap();
    let mut p = r.e.session.live.as_ref().unwrap().params.clone();
    p.delta = value;
    r.e.dispatch(Command::Preview(p)).unwrap();
    r.e.dispatch(Command::Drop).unwrap();
}

#[test]
fn one_item_matches_the_measured_channels() {
    let position = |r: &Rig| r.e.scene.item(r.c).unwrap().transform.translation;
    let mut r = rig(WORLD);
    let c = r.c;
    apply(&mut r, &[c], Tool::Move, dvec3(0.68, 0., 0.));
    near(position(&r), dvec3(1.2944, 0., 0.17));
    let mut r = rig(LOCAL);
    apply(&mut r, &[c], Tool::Move, dvec3(0.66, 0., 0.));
    near(position(&r), dvec3(1.3101, 0.1129, 0.));
    let mut r = rig(WORLD);
    apply(&mut r, &[c], Tool::Rotate, dvec3(-30., 0., 0.));
    near(turned(&r, c), dvec3(-25.66, 3.69, 3.90));
    near(position(&r), DVec3::X);
    let mut r = rig(LOCAL);
    apply(&mut r, &[c], Tool::Rotate, dvec3(45.5, 0., 0.));
    near(turned(&r, c), dvec3(42.09, 19.19, 27.44));
}

/// WLT-15: Scale changes the one channel, whatever axes are drawn.
#[test]
fn scale_is_the_items_own_channel() {
    for context in [WORLD, LOCAL, ActionContext::default()] {
        let mut r = rig(context);
        let c = r.c;
        apply(&mut r, &[c], Tool::Scale, dvec3(1., 1.5, 1.));
        let t = &r.e.scene.item(c).unwrap().transform;
        assert!(t.scale.abs_diff_eq(dvec3(1., 1.5, 1.), 1e-9), "{}", t.scale);
        assert!(t.shear.abs_diff_eq(DVec3::ZERO, 1e-9));
        near(turned(&r, c), dvec3(0., 0., 20.));
        near(place(&r, c), dvec3(1.732, 0., -1.));
    }
}

/// WLT-23, WLT-24: World has one center, the last item's.
#[test]
fn world_turns_and_spreads_about_the_last_item() {
    let mut r = rig(WORLD);
    let (c, d) = (r.c, r.d);
    apply(&mut r, &[d, c], Tool::Rotate, dvec3(-31., 0., 0.));
    near(place(&r, c), dvec3(1.732, -0.372, -0.342));
    near(place(&r, d), dvec3(3., 1., 0.));
    let mut r = rig(WORLD);
    apply(&mut r, &[d, c], Tool::Scale, dvec3(1.63, 1., 1.));
    near(place(&r, c), dvec3(0.933, 0., -1.));
    near(place(&r, d), dvec3(3., 1., 0.));
    for id in [c, d] {
        near(
            r.e.scene.item(id).unwrap().transform.scale,
            dvec3(1.63, 1., 1.),
        );
    }
}

/// WLT-21, WLT-22: World moves everything together; Local keeps every item
/// at its own center and moves each along its own axis.
#[test]
fn several_items_move_together_or_along_their_own_axes() {
    let mut r = rig(WORLD);
    let (c, d) = (r.c, r.d);
    apply(&mut r, &[d, c], Tool::Move, dvec3(0.5, 0., 0.));
    near(place(&r, c), dvec3(2.232, 0., -1.));
    near(place(&r, d), dvec3(3.5, 1., 0.));
    let mut r = rig(LOCAL);
    apply(&mut r, &[d, c], Tool::Move, dvec3(0.5, 0., 0.));
    for (id, from) in [(c, dvec3(1.732, 0., -1.)), (d, dvec3(3., 1., 0.))] {
        let axis = r.e.scene.world_matrix(id).unwrap().x_axis.truncate();
        near(place(&r, id), from + axis.normalize() * 0.5);
    }
    let mut r = rig(LOCAL);
    apply(&mut r, &[d, c], Tool::Rotate, dvec3(0., 0., 25.));
    near(place(&r, c), dvec3(1.732, 0., -1.));
    near(turned(&r, d), dvec3(0., 0., 70.));
    near(turned(&r, c), dvec3(0., 0., 45.));
}

/// WLT-10, WLT-20: one handle, at the last item's own center.
#[test]
fn the_handle_sits_on_the_last_item() {
    for context in [WORLD, LOCAL] {
        let mut r = rig(context);
        let (c, d) = (r.c, r.d);
        r.e.dispatch(Command::SelectItems(vec![d, c])).unwrap();
        r.e.dispatch(Command::Activate(Tool::Move)).unwrap();
        near(r.e.handle_frame().unwrap().center, dvec3(3., 1., 0.));
    }
}

/// In a component mode World is still Origin, until that is measured.
#[test]
fn component_modes_are_unchanged() {
    let origin = ActionContext {
        center: CenterMode::Origin,
        axis: AxisOrientation::Origin,
    };
    let frame = |context| {
        let mut r = rig(context);
        let c = r.c;
        r.e.dispatch(Command::SelectItem(Some(c))).unwrap();
        r.e.scene.item_mut(c).unwrap().mesh =
            Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
        r.e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
        r.e.dispatch(Command::Activate(Tool::Move)).unwrap();
        r.e.handle_frame().unwrap()
    };
    assert_eq!(frame(WORLD), frame(origin));
}
