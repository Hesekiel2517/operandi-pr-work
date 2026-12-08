//! UIC-307 (Jason 2026-11-27, GitHub #36): tools aren't modal. A command
//! that used to refuse "Drop or Cancel the active tool first" runs with a
//! tool open: the tool's work settles as its own step, the command is the
//! next step, and the tool starts again. Original test data.
use glam::DVec3;
use operandi_core::*;

/// One 2-unit box at the origin in Polygon mode with its top selected.
fn fixture() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.items.last_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(2.), 0)
        .unwrap()
        .into();
    let mesh = item.mesh.clone();
    let id = item.id;
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    let top = (0..mesh.faces.len())
        .find(|&f| mesh.normal(f).dot(DVec3::Y) > 0.9)
        .unwrap() as u32;
    e.scene.selection.faces = vec![top].into();
    e.history.undo.clear();
    e
}
fn tool(e: &Editor) -> Option<Tool> {
    e.session.live.as_ref().map(|l| l.tool)
}
fn points(e: &Editor) -> Vec<DVec3> {
    e.scene.active().unwrap().mesh.vertices.clone()
}
fn meshes(e: &Editor) -> usize {
    e.scene.items.iter().filter(|i| i.is_mesh()).count()
}

/// The fixture in Item mode, the box selected.
fn item_fixture() -> Editor {
    let mut e = fixture();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.history.undo.clear();
    e
}

#[test]
fn new_mesh_with_an_untouched_tool_keeps_it_on_the_new_mesh() {
    let mut e = item_fixture();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let before = e.history.undo.len();
    e.dispatch(Command::NewMesh).unwrap();
    assert_eq!(meshes(&e), 2);
    assert_eq!(tool(&e), Some(Tool::Move));
    // Only the new mesh is a step: the untouched tool added none.
    assert_eq!(e.history.undo.len(), before + 1);
    let new = e.scene.items.last().unwrap().id;
    assert_eq!(e.scene.selection.item, Some(new));
}

#[test]
fn new_mesh_after_a_drag_settles_the_drag_first() {
    let mut e = item_fixture();
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let start = e.history.undo.len();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::X;
    e.dispatch(Command::Preview(p)).unwrap();
    let moved = e.scene.item(first).unwrap().transform.clone();
    e.dispatch(Command::NewMesh).unwrap();
    assert_eq!(tool(&e), Some(Tool::Move));
    assert_eq!(e.session.live.as_ref().unwrap().params.delta, DVec3::ZERO);
    // The move is one step, the new mesh the next.
    assert_eq!(e.history.undo.len(), start + 2);
    assert_eq!(e.scene.item(first).unwrap().transform, moved);
    // Undo removes the new mesh; the box stays moved.
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(meshes(&e), 1);
    assert_eq!(e.scene.item(first).unwrap().transform, moved);
}

#[test]
fn a_component_tool_settles_for_new_mesh_and_rests_on_the_empty_mesh() {
    // Move on polygons can't start on an empty mesh: the new mesh is made
    // and the tool stays dropped, the edit kept (provisional, UIC-307).
    let mut e = fixture();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::X;
    e.dispatch(Command::Preview(p)).unwrap();
    let moved = points(&e);
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    assert_eq!(meshes(&e), 2);
    assert_eq!(tool(&e), None);
    assert_eq!(e.scene.item(first).unwrap().mesh.vertices, moved);
}

#[test]
fn a_refusal_that_isnt_about_the_tool_still_stands() {
    let mut e = fixture();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let before = e.clone();
    let r = e.dispatch(Command::NewNamedMesh("  ".into()));
    assert!(r.is_err());
    assert_eq!(tool(&e), Some(Tool::Move));
    assert_eq!(e.history.undo.len(), before.history.undo.len());
    assert_eq!(e.scene.items.len(), before.scene.items.len());
}

#[test]
fn a_mesh_stack_value_changes_with_move_live_in_item_mode() {
    // #36: Move live in Item mode, a Mesh Stack op's check box clicked in
    // Properties. The value changes and Move stays on.
    use crate::mesh_stack_tools::{add, cube, with_base};
    let (mut e, id) = with_base(cube());
    let op = add(
        &mut e,
        id,
        "pmodel.materialTag.item",
        serde_json::json!({ "materialName": "Red" }),
    );
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let values = serde_json::json!({ "materialName": "Blue" })
        .as_object()
        .unwrap()
        .clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    assert_eq!(tool(&e), Some(Tool::Move));
    let stack = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap();
    let json = format!("{:?}", stack.ops.last().unwrap().kind);
    assert!(json.contains("Blue"), "{json}");
}

/// The box with a camera, a spot light, a backdrop and an environment,
/// Move live on the box in Item mode and dragged one unit along X.
/// Returns the editor, the ids (camera, light, backdrop, environment) and
/// the undo length before the drag.
fn panel_fixture() -> (Editor, [u64; 4], usize) {
    let mut e = item_fixture();
    let mesh = e.scene.active().unwrap().id;
    let made = |e: &mut Editor, c: Command| {
        e.dispatch(c).unwrap();
        e.scene.items.last().unwrap().id
    };
    let camera = made(&mut e, Command::NewCamera);
    let light = made(&mut e, Command::NewLight(camera_light::LightKind::Spot));
    let backdrop = made(&mut e, Command::NewBackdrop);
    let existing = e.scene.environments().next().map(|i| i.id);
    let environment = match existing {
        Some(id) => id,
        None => made(
            &mut e,
            Command::AddItem(item_list::AddItemKind::Environment),
        ),
    };
    e.dispatch(Command::SelectItem(Some(mesh))).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let start = e.history.undo.len();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::X;
    e.dispatch(Command::Preview(p)).unwrap();
    (e, [camera, light, backdrop, environment], start)
}

#[test]
fn properties_panel_edits_run_with_a_dragged_tool_on() {
    // UIC-307 part 2: the Render, Environment, Camera, Light and Backdrop
    // panels are no longer greyed while a tool is on. Each of their
    // commands settles the drag as one step, runs as the next, and Move
    // stays on, started again from zero.
    let (base, [camera, light, backdrop, environment], start) = panel_fixture();
    let mesh = base.scene.selection.item.unwrap();
    let moved = base.scene.item(mesh).unwrap().transform.clone();
    let mut render = base.scene.render.clone();
    render.samples += 7;
    let commands = [
        ("render settings", Command::SetRenderSettings(render)),
        ("render camera", Command::SetRenderCamera(camera)),
        (
            "environment",
            Command::EditEnvironment {
                item: environment,
                edit: environment::EnvironmentEdit::Intensity(3.5),
            },
        ),
        (
            "camera",
            Command::EditCamera {
                item: camera,
                edit: camera_light::CameraEdit::FocalLength(0.085),
            },
        ),
        (
            "light",
            Command::EditLight {
                item: light,
                edit: camera_light::LightEdit::Dissolve(0.25),
            },
        ),
        (
            "backdrop",
            Command::EditBackdrop {
                item: backdrop,
                edit: backdrop::BackdropEdit::Flip(true),
            },
        ),
    ];
    for (name, command) in commands {
        let mut e = base.clone();
        let before = e.scene.clone();
        e.dispatch(command)
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(tool(&e), Some(Tool::Move), "{name}");
        assert_eq!(
            e.session.live.as_ref().unwrap().params.delta,
            DVec3::ZERO,
            "{name}"
        );
        assert_eq!(e.history.undo.len(), start + 2, "{name}");
        assert_eq!(e.scene.item(mesh).unwrap().transform, moved, "{name}");
        let edited = e.scene.clone();
        assert!(edited != before, "{name} changed nothing");
        // Undo takes back the panel edit only; the box stays moved.
        e.dispatch(Command::Drop).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene.item(mesh).unwrap().transform, moved, "{name}");
        assert!(e.scene != edited, "{name} wasn't undone");
        e.dispatch(Command::Undo).unwrap();
        assert!(e.scene.item(mesh).unwrap().transform != moved, "{name}");
    }
}

#[test]
fn surface_and_transform_commands_settle_a_dragged_tool() {
    // UIC-307 part 2: Smoothing, Subdivision, Tab, and Item > Transform's
    // Reset and Freeze used to refuse (or, for Reset, run beside the tool
    // and record its preview). Each now settles the drag as one step, runs
    // as the next, and Move stays on.
    let (base, [camera, ..], start) = panel_fixture();
    let mesh = base.scene.selection.item.unwrap();
    let mut smoothing = base.scene.smoothing.clone();
    smoothing.amount += 10.;
    let mut subdivision = base
        .scene
        .item(mesh)
        .unwrap()
        .subdivision
        .clone()
        .unwrap_or_default();
    subdivision.subdivision_level += 1;
    let mut typed = base.scene.item(mesh).unwrap().transform.clone();
    typed.translation.y += 5.;
    let mut other = base.scene.item(camera).unwrap().transform.clone();
    other.translation.x += 1.;
    let reset = camera_props::TransformReset::Position;
    let commands = [
        (
            "smoothing",
            Command::SetSmoothing {
                settings: smoothing,
                continuing: false,
            },
        ),
        ("subdivision", Command::SetSubdivision(subdivision)),
        (
            "tab",
            Command::ToggleSubdivision(subdivision::Toggle::Subdivision),
        ),
        (
            "typed transform",
            Command::ItemTransform {
                item: mesh,
                transform: typed,
            },
        ),
        (
            "another item's transform",
            Command::ItemTransform {
                item: camera,
                transform: other,
            },
        ),
        (
            "reset",
            Command::ResetTransform {
                items: vec![mesh],
                part: reset,
            },
        ),
        (
            "freeze transform",
            Command::FreezeTransform {
                items: vec![mesh],
                part: camera_props::TransformReset::All,
            },
        ),
    ];
    for (name, command) in commands {
        let mut e = base.clone();
        let dragged = e.scene.clone();
        e.dispatch(command)
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(tool(&e), Some(Tool::Move), "{name}");
        assert_eq!(
            e.session.live.as_ref().unwrap().params.delta,
            DVec3::ZERO,
            "{name}"
        );
        assert_eq!(e.history.undo.len(), start + 2, "{name}");
        assert!(e.scene != dragged, "{name} changed nothing");
        // Undo takes back the command only: the drag stands.
        e.dispatch(Command::Drop).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(
            e.scene.item(mesh).unwrap().transform,
            dragged.item(mesh).unwrap().transform,
            "{name}"
        );
        assert_eq!(
            e.scene.item(mesh).unwrap().mesh.vertices,
            dragged.item(mesh).unwrap().mesh.vertices,
            "{name}"
        );
    }
}

#[test]
fn items_list_and_uv_map_commands_settle_a_dragged_component_tool() {
    // UIC-307 part 2: the Items list's Duplicate and Instance and the UV
    // map list's New Map run with Move on in Polygon mode. The drag is
    // one step, the command the next, and Move stays on.
    let mut base = fixture();
    base.dispatch(Command::Activate(Tool::Move)).unwrap();
    let start = base.history.undo.len();
    let mut p = base.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::X;
    base.dispatch(Command::Preview(p)).unwrap();
    let dragged = points(&base);
    let first = base.scene.active().unwrap().id;
    let commands = [
        ("new uv map", Command::UvMap(uv_maps::UvMapEdit::New(None))),
        ("instance", Command::InstanceItems),
        ("duplicate", Command::DuplicateItem),
    ];
    for (name, command) in commands {
        let mut e = base.clone();
        let before = e.scene.clone();
        e.dispatch(command)
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(tool(&e), Some(Tool::Move), "{name}");
        assert_eq!(
            e.session.live.as_ref().unwrap().params.delta,
            DVec3::ZERO,
            "{name}"
        );
        assert_eq!(e.history.undo.len(), start + 2, "{name}");
        assert!(e.scene != before, "{name} changed nothing");
        assert_eq!(
            e.scene.item(first).unwrap().mesh.vertices,
            dragged,
            "{name}"
        );
        e.dispatch(Command::Drop).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(
            e.scene.item(first).unwrap().mesh.vertices,
            dragged,
            "{name}"
        );
        assert_eq!(e.scene.items.len(), base.scene.items.len(), "{name}");
    }
}

/// How far the lopsided corner is pulled. Symmetrize only pairs points
/// that mirror to within 1% of the mesh's diagonal (SYM-SZ-03; about
/// 0.035 on this box), so the pull stays inside that.
const LOPSIDED_PULL: DVec3 = DVec3::new(0.01, 0., 0.02);

/// The fixture with X Symmetry on and one corner pulled slightly out of
/// place, so the two halves differ and Symmetrize has something to do.
fn lopsided_fixture() -> Editor {
    let mut e = fixture();
    e.dispatch(Command::Symmetry(Symmetry::x())).unwrap();
    let item = e.scene.active_mut().unwrap();
    let corner = (0..item.mesh.vertices.len())
        .find(|&v| {
            let p = item.mesh.vertices[v];
            p.x > 0. && p.y < 0. && p.z > 0.
        })
        .unwrap();
    item.mesh.vertices[corner] += LOPSIDED_PULL;
    e.history.undo.clear();
    e
}

#[test]
fn symmetry_menu_commands_settle_a_dragged_tool() {
    // UIC-307 part 2: the Symmetry menu's Symmetrize rows and Select
    // Symmetrical run with Move on and dragged. The drag is kept as its
    // own step, the command is the next, Move starts again, and undoing
    // everything gives back the mesh as it started.
    let start = lopsided_fixture();
    let mut base = start.clone();
    base.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = base.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::new(0., 0.5, 0.);
    base.dispatch(Command::Preview(p)).unwrap();
    let dragged = points(&base);
    assert_ne!(dragged, points(&start), "the drag moved nothing");
    let commands = [
        (
            "symmetrize positive",
            Command::Symmetrize(SymmetrizeSide::Positive),
            true,
        ),
        (
            "symmetrize negative",
            Command::Symmetrize(SymmetrizeSide::Negative),
            true,
        ),
        (
            "symmetrize polygons positive",
            Command::SymmetrizePolygons {
                side: SymmetrizeSide::Positive,
                merge: true,
            },
            true,
        ),
        ("select symmetrical", Command::SelectSymmetrical, false),
    ];
    for (name, command, edits) in commands {
        let mut e = base.clone();
        e.dispatch(command)
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        assert_eq!(tool(&e), Some(Tool::Move), "{name}");
        assert_eq!(
            e.session.live.as_ref().unwrap().params.delta,
            DVec3::ZERO,
            "{name}: the restarted tool carries the old drag"
        );
        if edits {
            assert_ne!(points(&e), dragged, "{name} changed nothing");
        }
        // Drop the restarted tool, then take every step back.
        e.dispatch(Command::Drop).unwrap();
        let steps = e.history.undo.len();
        assert!(steps >= 1, "{name}: the drag left no step");
        for _ in 0..steps {
            e.dispatch(Command::Undo).unwrap();
        }
        assert_eq!(points(&e), points(&start), "{name}: undo left a mark");
        assert_eq!(
            e.scene.active().unwrap().mesh.faces.len(),
            start.scene.active().unwrap().mesh.faces.len(),
            "{name}"
        );
    }
}

#[test]
fn the_symmetry_tool_takes_over_from_a_dragged_tool() {
    // The menu's Symmetry Tool row is a tool like any other: picking it
    // with Move dragged keeps the drag as a step and switches tools.
    let start = lopsided_fixture();
    let mut e = start.clone();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::new(0., 0.5, 0.);
    e.dispatch(Command::Preview(p)).unwrap();
    let dragged = points(&e);
    e.dispatch(Command::Activate(Tool::SymmetryTool)).unwrap();
    assert_eq!(tool(&e), Some(Tool::SymmetryTool));
    assert_eq!(points(&e), dragged, "switching tools lost the drag");
    e.dispatch(Command::Cancel).unwrap();
    let steps = e.history.undo.len();
    assert_eq!(steps, 1, "the drag is one step, the untouched tool none");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(points(&e), points(&start));
}
