//! Action Center rule sheet v6, A-AUTO (ACR-Q38, Jason 2026-11-30):
//! Automatic's axes, and (none)'s, are the work plane's when the work
//! plane has been set off the world's ground plane (fixed to YZ or XY);
//! otherwise the World's. Origin's centre and axes are a fixed work
//! plane's, tilt included, else the World's (ACR-Q49, 2026-12-07). Move,
//! Rotate and Scale take their typed values in that frame, on a mesh and
//! on items; the preview equals the dropped result and undo round-trips.
use glam::{DMat3, DMat4, DQuat, DVec3, EulerRot, dvec3};
use operandi_core::*;

/// The frame of a work plane fixed to `plane` (1 = YZ, 2 = XY): the
/// plane's normal on Y, as the ground's is.
fn plane_axes(plane: u8) -> DMat3 {
    match plane {
        1 => DMat3::from_cols(dvec3(0., -1., 0.), dvec3(1., 0., 0.), dvec3(0., 0., 1.)),
        2 => DMat3::from_cols(dvec3(1., 0., 0.), dvec3(0., 0., 1.), dvec3(0., -1., 0.)),
        _ => DMat3::IDENTITY,
    }
}

fn mode(key: &str) -> ActionContext {
    NamedMode::named(key)
        .unwrap()
        .context(ActionContext::default(), &ViewAnswers::default())
}

/// Where `set_plane` puts the work plane's centre.
const PLANE_CENTRE: DVec3 = dvec3(0.5, 0.25, -1.);

fn set_plane(e: &mut Editor, fixed: bool, plane: u8) {
    e.dispatch(Command::Workplane(scene::Workplane {
        rotation: None,
        fixed,
        plane,
        center: PLANE_CENTRE,
    }))
    .unwrap();
}

/// A tool with the values typed into it.
#[derive(Clone, Copy, Debug)]
struct Use {
    tool: Tool,
    moved: DVec3,
    turned: DVec3,
    scaled: DVec3,
}
const USES: [Use; 3] = [
    Use {
        tool: Tool::Move,
        moved: dvec3(0.5, -0.25, 1.5),
        turned: DVec3::ZERO,
        scaled: DVec3::ONE,
    },
    Use {
        tool: Tool::Rotate,
        moved: DVec3::ZERO,
        turned: dvec3(20., -35., 50.),
        scaled: DVec3::ONE,
    },
    Use {
        tool: Tool::Scale,
        moved: DVec3::ZERO,
        turned: DVec3::ZERO,
        scaled: dvec3(2., 0.5, 1.25),
    },
];

impl Use {
    fn params(self, e: &Editor) -> Parameters {
        let live = e.session.live.as_ref().unwrap().params.clone();
        Parameters {
            delta: match self.tool {
                Tool::Move => self.moved,
                Tool::Rotate => self.turned,
                _ => self.scaled,
            },
            ..live
        }
    }
    /// The world edit about `center` in `axes`, as the rule sheet has it
    /// for any point v: C + B·(R·((Bᵀ·(v − C))·s) + d).
    fn edit(self, center: DVec3, axes: DMat3) -> DMat4 {
        let turn = DQuat::from_euler(
            EulerRot::XYZ,
            self.turned.x.to_radians(),
            self.turned.y.to_radians(),
            self.turned.z.to_radians(),
        );
        let b = DMat4::from_mat3(axes);
        DMat4::from_translation(center)
            * b
            * DMat4::from_translation(self.moved)
            * DMat4::from_quat(turn)
            * DMat4::from_scale(self.scaled)
            * b.transpose()
            * DMat4::from_translation(-center)
    }
}

/// Run `u`: the preview is what Drop keeps, in one undo step that undoes
/// and redoes.
fn apply(e: &mut Editor, u: Use) {
    let start = e.scene.clone();
    let steps = e.history.undo.len();
    e.dispatch(Command::Activate(u.tool)).unwrap();
    e.dispatch(Command::Preview(u.params(e)))
        .unwrap_or_else(|err| panic!("{:?}: {err}", u.tool));
    let previewed = e.scene.clone();
    e.dispatch(Command::Drop).unwrap();
    assert!(e.scene == previewed, "{:?}: preview = dropped", u.tool);
    assert_eq!(e.history.undo.len(), steps + 1, "{:?}: one step", u.tool);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene == start, "{:?}: undo", u.tool);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene == previewed, "{:?}: redo", u.tool);
}

/// A box off the origin, not a cube, in Polygon mode with nothing
/// selected: the tools move the whole mesh.
fn mesh_editor() -> (Editor, DVec3) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let centre = dvec3(2., 1., -0.5);
    e.scene.active_mut().unwrap().mesh =
        Mesh::box_mesh(centre, dvec3(1., 2., 3.), 0).unwrap().into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    (e, centre)
}

fn points(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.clone()
}

/// The mesh after `u` under `context` with the work plane as given.
fn mesh_after(context: ActionContext, fixed: bool, plane: u8, u: Use) -> Vec<DVec3> {
    let (mut e, _) = mesh_editor();
    set_plane(&mut e, fixed, plane);
    e.dispatch(Command::ActionContext(context)).unwrap();
    apply(&mut e, u);
    points(&e)
}

fn expect(points: &[DVec3], start: &[DVec3], edit: DMat4, what: &str) {
    for (p, s) in points.iter().zip(start) {
        let want = edit.transform_point3(*s);
        assert!(p.distance(want) < 1e-9, "{what}: {p} vs {want}");
    }
}

#[test]
fn automatic_and_none_take_the_work_planes_axes_on_a_mesh() {
    let (start, centre) = {
        let (e, c) = mesh_editor();
        (points(&e), c)
    };
    for u in USES {
        for plane in [1, 2] {
            let what = format!("{:?}, plane {plane}", u.tool);
            // Automatic and (none): the box's middle, the plane's axes.
            for context in [mode("automatic"), mode("none")] {
                expect(
                    &mesh_after(context, true, plane, u),
                    &start,
                    u.edit(centre, plane_axes(plane)),
                    &format!("{what}, {:?}", context.center),
                );
            }
            // Selection Center Auto Axis has Automatic's axes too.
            expect(
                &mesh_after(mode("selection center auto axis"), true, plane, u),
                &start,
                u.edit(centre, plane_axes(plane)),
                &format!("{what}, Selection Center Auto Axis"),
            );
            // Origin: the fixed work plane's centre and axes (ACR-Q49).
            expect(
                &mesh_after(mode("origin"), true, plane, u),
                &start,
                u.edit(PLANE_CENTRE, plane_axes(plane)),
                &format!("{what}, Origin"),
            );
            // Automatic's centre with Origin's axes, from the Axis list.
            let mixed = mode("automatic").with_axis(AxisRule::Origin, &ViewAnswers::default());
            expect(
                &mesh_after(mixed, true, plane, u),
                &start,
                u.edit(centre, plane_axes(plane)),
                &format!("{what}, Automatic + Origin axis"),
            );
        }
        // Not set off world: the automatic plane (whatever it last was),
        // or fixed to the ground plane. World axes.
        for (fixed, plane) in [(false, 1), (false, 2), (true, 0)] {
            for context in [mode("automatic"), mode("none")] {
                expect(
                    &mesh_after(context, fixed, plane, u),
                    &start,
                    u.edit(centre, DMat3::IDENTITY),
                    &format!("{:?}, fixed {fixed}, plane {plane}", u.tool),
                );
            }
        }
    }
}

/// Two items, one turned and one a child of a moved parent, in Items mode.
struct Items {
    e: Editor,
    a: u64,
    b: u64,
}

fn items(context: ActionContext, fixed: bool, plane: u8) -> Items {
    let mut e = Editor::default();
    let new_item = |e: &mut Editor, at: DVec3, turn: DVec3| {
        e.dispatch(Command::NewMesh).unwrap();
        let id = e.scene.active().unwrap().id;
        let item = e.scene.item_mut(id).unwrap();
        item.transform.translation = at;
        item.transform.rotation = turn;
        id
    };
    let parent = new_item(&mut e, dvec3(4., 0., 0.), DVec3::ZERO);
    let a = new_item(&mut e, dvec3(1., 2., 0.), dvec3(0., 0.6, 0.));
    let b = new_item(&mut e, dvec3(0., 1., 2.), DVec3::ZERO);
    e.scene.set_parent(b, Some(parent), false).unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::SelectItems(vec![a, b])).unwrap();
    set_plane(&mut e, fixed, plane);
    e.dispatch(Command::ActionContext(context)).unwrap();
    Items { e, a, b }
}

fn world(e: &Editor, id: u64) -> DMat4 {
    e.scene.world_matrix(id).unwrap()
}

#[test]
fn automatic_and_none_take_the_work_planes_axes_in_items_mode() {
    // An even scale, so no item leans (an uneven one along axes turned
    // from an item's own is the item-shear job).
    let even = Use {
        scaled: DVec3::splat(1.5),
        ..USES[2]
    };
    for u in [USES[0], USES[1], even] {
        for plane in [1, 2] {
            for context in [mode("automatic"), mode("none")] {
                let mut r = items(context, true, plane);
                let before = [world(&r.e, r.a), world(&r.e, r.b)];
                apply(&mut r.e, u);
                for (id, was) in [r.a, r.b].into_iter().zip(before) {
                    // Each item about its own pivot, in the plane's axes.
                    let want = u.edit(was.w_axis.truncate(), plane_axes(plane)) * was;
                    assert!(
                        world(&r.e, id).abs_diff_eq(want, 1e-9),
                        "{:?}, plane {plane}, {:?}",
                        u.tool,
                        context.center
                    );
                }
            }
            // Origin: about the fixed work plane's centre, in its axes
            // (ACR-Q49).
            let mut r = items(mode("origin"), true, plane);
            let before = [world(&r.e, r.a), world(&r.e, r.b)];
            apply(&mut r.e, u);
            for (id, was) in [r.a, r.b].into_iter().zip(before) {
                let want = u.edit(PLANE_CENTRE, plane_axes(plane)) * was;
                assert!(
                    world(&r.e, id).abs_diff_eq(want, 1e-9),
                    "{:?}, Origin",
                    u.tool
                );
            }
        }
    }
}

/// With the work plane as the world has it, (none) in Items mode still
/// writes the typed values straight into the channels (ACR-Q31).
#[test]
fn none_in_items_mode_still_writes_channels_on_the_worlds_plane() {
    for (fixed, plane) in [(false, 1), (true, 0)] {
        let mut r = items(mode("none"), fixed, plane);
        let was = r.e.scene.item(r.a).unwrap().transform.clone();
        apply(&mut r.e, USES[1]);
        let now = &r.e.scene.item(r.a).unwrap().transform;
        let added = USES[1].turned.map(f64::to_radians);
        assert!(now.rotation.abs_diff_eq(was.rotation + added, 1e-12));
        assert_eq!(now.translation, was.translation);
    }
}

#[test]
fn the_work_planes_axes_are_its_planes_frame_only_when_set_off_world() {
    let mut e = Editor::default();
    assert_eq!(e.scene.workplane_axes(), None);
    for (fixed, plane, axes) in [
        (true, 1, Some(plane_axes(1))),
        (true, 2, Some(plane_axes(2))),
        (true, 0, None),
        (false, 1, None),
        (false, 2, None),
    ] {
        set_plane(&mut e, fixed, plane);
        assert_eq!(
            e.scene.workplane_axes(),
            axes,
            "fixed {fixed}, plane {plane}"
        );
        let auto = AxisOrientation::World.basis_in(&e.scene).unwrap();
        assert_eq!(auto, axes.unwrap_or(DMat3::IDENTITY));
        // Origin's follow any fixed plane (ACR-Q49), the ground one too.
        let origin = AxisOrientation::Origin.basis_in(&e.scene).unwrap();
        let want = if fixed {
            plane_axes(plane)
        } else {
            DMat3::IDENTITY
        };
        assert!(
            origin.abs_diff_eq(want, 1e-12),
            "fixed {fixed}, plane {plane}"
        );
    }
    // Each frame is right-handed with the plane's normal on Y.
    for (plane, normal) in [(1, DVec3::X), (2, DVec3::Z)] {
        let b = plane_axes(plane);
        assert_eq!(b.y_axis, normal);
        assert!((b.determinant() - 1.).abs() < 1e-12);
    }
}

/// ACR-Q49 (Jason, 2026-12-07): Origin's centre and axes are the work
/// plane's once the plane is fixed, aligned onto a slanted part included,
/// and the world origin and World axes while the work plane is automatic.
#[test]
fn origin_takes_the_fixed_work_planes_centre_and_axes() {
    let (start, _) = {
        let (e, c) = mesh_editor();
        (points(&e), c)
    };
    let tilt = DMat3::from_quat(DQuat::from_euler(EulerRot::XYZ, 0.4, 0.2, -0.3));
    let tilted = scene::Workplane::fixed_with_frame(PLANE_CENTRE, tilt);
    for u in USES {
        let (mut e, _) = mesh_editor();
        e.dispatch(Command::Workplane(tilted.clone())).unwrap();
        e.dispatch(Command::ActionContext(mode("origin"))).unwrap();
        assert_eq!(e.scene.workplane_origin(), PLANE_CENTRE);
        assert!(e.scene.workplane_origin_axes().abs_diff_eq(tilt, 1e-12));
        apply(&mut e, u);
        expect(
            &points(&e),
            &start,
            u.edit(PLANE_CENTRE, e.scene.workplane.frame()),
            &format!("{:?}, aligned plane", u.tool),
        );
        // The automatic work plane leaves Origin at the world origin.
        expect(
            &mesh_after(mode("origin"), false, 1, u),
            &start,
            u.edit(DVec3::ZERO, DMat3::IDENTITY),
            &format!("{:?}, automatic plane", u.tool),
        );
    }
}
