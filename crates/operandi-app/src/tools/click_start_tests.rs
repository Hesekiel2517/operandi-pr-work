//! Click to start in the app (tool-click-start-2026-11-16): an armed tool
//! shows its values and status but no handles and no change; the first
//! press in the view makes it live at the click and goes on as the tool's
//! own press (CS-15); Apply runs once and stays armed.
use crate::tests::{box_app, draw, pointer};
use crate::*;

pub(crate) const SIZE: Vec2 = vec2(1440., 1600.);

/// A 2 m box seen from the front, flags honoured as in the real app.
pub(crate) fn app(ctx: &Context, mode: Mode) -> Operandi {
    theme::install(ctx);
    let mut a = box_app();
    a.click_to_start = true;
    a.camera.view = View::Front;
    a.run(Command::Mode(mode));
    a.editor.history.undo.clear();
    for _ in 0..3 {
        draw(&mut a, ctx, SIZE, vec![]);
    }
    a
}
fn points(a: &Operandi) -> Vec<DVec3> {
    a.editor.scene.active().unwrap().mesh.vertices.clone()
}
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, by: Vec2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for step in 1..=4 {
        draw(
            a,
            ctx,
            SIZE,
            vec![Event::PointerMoved(from + by * (step as f32 / 4.))],
        );
    }
    draw(
        a,
        ctx,
        SIZE,
        vec![pointer(from + by, false, Modifiers::NONE)],
    );
}
pub(crate) fn screen(a: &Operandi, p: DVec3) -> Pos2 {
    a.camera.project(p, a.viewport_rect).unwrap().0
}

/// CS-01/06: picking Bend arms it: no handles, no change, the status says
/// how to start. CS-02/10/11/14, BN-30a: the first press puts the centre
/// on the face under the pointer, Axis Z, spine fitted.
#[test]
fn bend_arms_then_the_first_press_starts_it_on_the_surface() {
    let ctx = Context::default();
    let mut a = app(&ctx, Mode::Vertex);
    let before = points(&a);
    a.execute("bend");
    assert_eq!(a.editor.armed_tool(), Some(Tool::Bend), "{}", a.status);
    assert_eq!(
        a.status,
        "Click in a view to start Bend, or set values and press Apply."
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.handles(a.viewport_rect).is_empty());
    let centre = screen(&a, DVec3::ZERO);
    assert_eq!(a.bend_hit(centre, a.viewport_rect), None, "no ring yet");
    assert_eq!(points(&a), before);
    // The front face is the one facing the eye.
    let (eye, ..) = a.camera.basis();
    let at = screen(&a, DVec3::new(0.5, 0.2, 0.));
    drag(&mut a, &ctx, at, vec2(0., 0.));
    assert!(!a.editor.is_armed(), "{}", a.status);
    let b = a.editor.session.live.as_ref().unwrap().params.bend;
    assert!(
        (b.base.z - eye.z.signum()).abs() < 1e-6,
        "on the face: {}",
        b.base
    );
    assert!(
        (b.base.x - 0.5).abs() < 0.05 && (b.base.y - 0.2).abs() < 0.05,
        "{}",
        b.base
    );
    assert_eq!(b.axis, 2, "the front plane's normal");
    assert!(
        b.spine.x < -1.4 && b.spine.y == 0.,
        "fitted -X: {}",
        b.spine
    );
    assert!(
        !a.handles(a.viewport_rect).is_empty()
            || a.bend_hit(screen(&a, b.base + b.spine), a.viewport_rect)
                .is_some()
    );
}

/// BRD-20: the press that starts Bend puts the centre there, and the same
/// drag bends from the panel's Angle, with the centre staying put. Nothing
/// was bent before the press, so it records no step of its own.
#[test]
fn the_press_that_starts_bend_also_bends() {
    let ctx = Context::default();
    for angle in [0., 10.] {
        let mut a = app(&ctx, Mode::Vertex);
        let before = points(&a);
        a.execute("bend");
        a.execute(&format!("tool.attr xfrm.bend angle {angle}"));
        let at = screen(&a, DVec3::new(0.5, 0.2, 0.));
        let press = a.click_point(at, a.viewport_rect).unwrap();
        drag(&mut a, &ctx, at, vec2(-100., 40.));
        let b = a.editor.session.live.as_ref().unwrap().params.bend;
        let want = angle - 0.5_f64.to_degrees();
        assert!((b.angle - want).abs() < 0.01, "{} ({})", b.angle, a.status);
        assert!((b.base - press).length() < 1e-9, "{}", b.base);
        assert!(a.editor.history.undo.is_empty(), "one bend so far");
        assert_ne!(points(&a), before);
        a.run(Command::Cancel);
        assert_eq!(points(&a), before);
    }
}

/// CS-21/22 through the panel's commands: Apply runs once and stays armed;
/// Drop of a never-clicked tool changes nothing.
#[test]
fn apply_runs_once_and_drop_changes_nothing() {
    let ctx = Context::default();
    let mut a = app(&ctx, Mode::Vertex);
    let before = points(&a);
    a.execute("bend");
    a.execute("tool.attr xfrm.bend angle 90");
    assert_eq!(points(&a), before, "armed: values only");
    a.run(Command::Drop);
    assert_eq!(points(&a), before);
    assert!(a.editor.history.undo.is_empty());
    a.execute("bend");
    a.execute("tool.attr xfrm.bend angle 90");
    a.run(Command::Apply);
    assert_ne!(points(&a), before);
    assert_eq!(a.editor.history.undo.len(), 1);
    assert!(a.editor.is_armed());
}

/// TPN-04 (GitHub #545): once a click has started an armed tool, its Apply
/// stays in the panel, greyed with the reason (UIC-117).
#[test]
fn apply_is_greyed_once_a_click_started_the_tool() {
    use crate::tool_form::{Item, ToolForm};
    fn apply(a: &Operandi) -> Option<(bool, String)> {
        let mut form = ToolForm::<Parameters>::new();
        crate::live_fields::live_footer(a, &mut form);
        form.items.iter().find_map(|item| match item {
            Item::Buttons(row) => row
                .iter()
                .find(|b| b.label == "Apply")
                .map(|b| (b.enabled, b.why.clone())),
            _ => None,
        })
    }
    let ctx = Context::default();
    let mut a = app(&ctx, Mode::Vertex);
    a.execute("bend");
    assert!(a.editor.is_armed());
    assert_eq!(apply(&a).map(|b| b.0), Some(true));
    a.run(Command::ToolClick {
        point: DVec3::ZERO,
        plane: 0,
    });
    assert!(a.editor.started_from_armed(), "{}", a.status);
    let (enabled, why) = apply(&a).expect("Apply stays in its place");
    assert!(!enabled);
    assert!(why.contains("before the tool starts"), "{why}");
}

/// Edge Bevel and Vertex Bevel start at once too (2026-11-23): picked on a
/// selection, each shows its gizmo with no click and leaves the mesh as it
/// was until a drag.
#[test]
fn edge_and_vertex_bevel_show_their_gizmo_at_once() {
    let ctx = Context::default();
    for (mode, tool) in [
        (Mode::Edge, Tool::EdgeBevel),
        (Mode::Vertex, Tool::VertexBevel),
    ] {
        let mut a = app(&ctx, mode);
        let edge = a.editor.scene.active().unwrap().mesh.edges()[0];
        match mode {
            Mode::Edge => a.editor.scene.selection.edges = vec![edge].into(),
            _ => a.editor.scene.selection.vertices = vec![edge.0].into(),
        }
        let before = points(&a);
        a.activate(tool);
        assert!(
            a.editor.session.live.is_some() && !a.editor.is_armed(),
            "{tool:?}: {}",
            a.status
        );
        draw(&mut a, &ctx, SIZE, vec![]);
        assert!(
            !a.handles(a.viewport_rect).is_empty(),
            "{tool:?}: the gizmo shows without a click"
        );
        assert_eq!(points(&a), before, "{tool:?}: picking it changed nothing");
    }
}

/// Polygon Bevel starts at once (CS-Q01 revisited 2026-11-23): picking it
/// shows its handles on the selection with no click and no change to the
/// mesh, and a drag anywhere then bevels as before.
#[test]
fn bevel_shows_its_handles_at_once_and_drags_the_bevel() {
    let ctx = Context::default();
    let mut a = app(&ctx, Mode::Polygon);
    a.editor.scene.selection.faces = [0].into_iter().collect();
    let before = points(&a);
    a.activate(Tool::Bevel);
    assert!(
        a.editor.session.live.is_some() && !a.editor.is_armed(),
        "{}",
        a.status
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(
        !a.handles(a.viewport_rect).is_empty(),
        "the gizmo shows without a click"
    );
    assert_eq!(points(&a), before, "picking Bevel changed nothing yet");
    let from = a.viewport_rect.left_top() + vec2(120., 120.);
    drag(&mut a, &ctx, from, vec2(0., -60.));
    assert_eq!(a.editor.live_tool_label(), Some("Bevel"));
    assert_ne!(points(&a), before, "the drag bevelled: {}", a.status);
    // Vertex Extrude still starts at once.
    a.run(Command::Drop);
    a.run(Command::Mode(Mode::Vertex));
    a.editor.scene.selection.vertices = vec![0].into();
    a.activate(Tool::VertexExtrude);
    assert!(
        a.editor.session.live.is_some() && !a.editor.is_armed(),
        "{}",
        a.status
    );
}

/// The tools that build on the selection, with the mode each works in.
pub(crate) const BUILD_ON_THE_SELECTION: [(Tool, Mode); 15] = [
    (Tool::Bevel, Mode::Polygon),
    (Tool::TwistBevel, Mode::Polygon),
    (Tool::Extrude, Mode::Polygon),
    (Tool::SmoothShift, Mode::Polygon),
    (Tool::Thicken, Mode::Polygon),
    (Tool::Inset, Mode::Polygon),
    (Tool::Shift, Mode::Polygon),
    (Tool::Push, Mode::Polygon),
    (Tool::EdgeBevel, Mode::Edge),
    (Tool::EdgeChamfer, Mode::Edge),
    (Tool::EdgeExtend, Mode::Edge),
    (Tool::EdgeExtrude, Mode::Edge),
    (Tool::VertexBevel, Mode::Vertex),
    (Tool::VertexExtrude, Mode::Vertex),
    (Tool::Push, Mode::Vertex),
];

/// `app` with one element of `mode` selected and `tool` picked. Returns the
/// scene as it was before the pick.
pub(crate) fn picked(ctx: &Context, tool: Tool, mode: Mode) -> (Operandi, operandi_core::Scene) {
    let mut a = app(ctx, mode);
    let edge = a.editor.scene.active().unwrap().mesh.edges()[0];
    match mode {
        Mode::Polygon => a.editor.scene.selection.faces = vec![0].into(),
        Mode::Edge => a.editor.scene.selection.edges = vec![edge].into(),
        _ => a.editor.scene.selection.vertices = vec![edge.0].into(),
    }
    // Off the straight-on view, so no arrow points at the eye.
    a.camera.view = View::Perspective;
    let before = a.editor.scene.clone();
    a.activate(tool);
    draw(&mut a, ctx, SIZE, vec![]);
    (a, before)
}

/// UIC-77 (Jason 2026-12-29): a tool that only needs the selection shows its
/// handles as soon as it's picked, and neither picking it, clicking off or on
/// a handle (with a small slip of the hand) nor dropping it changes anything.
#[test]
fn selection_tools_show_handles_at_once_and_a_click_changes_nothing() {
    let ctx = Context::default();
    for (tool, mode) in BUILD_ON_THE_SELECTION {
        let (mut a, before) = picked(&ctx, tool, mode);
        let r = a.viewport_rect;
        assert!(
            a.editor.session.live.is_some() && !a.editor.is_armed(),
            "{tool:?}: {}",
            a.status
        );
        assert!(!a.handles(r).is_empty(), "{tool:?} shows its handles");
        assert_eq!(a.editor.scene, before, "{tool:?}: picking changed nothing");
        let handle = a.handles(r)[0].2;
        for at in [r.left_top() + vec2(120., 120.), handle] {
            for slip in [vec2(0., 0.), vec2(2., -2.)] {
                drag(&mut a, &ctx, at, slip);
                assert_eq!(
                    a.editor.scene, before,
                    "{tool:?}: a click at {at} (slip {slip}) changed nothing"
                );
            }
        }
        assert!(!a.handles(r).is_empty(), "{tool:?} keeps its handles");
        a.run(Command::Drop);
        assert_eq!(a.editor.scene, before, "{tool:?}: nor did dropping it");
        assert!(a.editor.history.undo.is_empty(), "{tool:?}: no undo step");
    }
}

/// UIC-77: the first drag works straight away, on a handle and anywhere else,
/// and one Undo path takes it all back.
#[test]
fn selection_tools_drag_without_a_click_first() {
    let ctx = Context::default();
    for (tool, mode) in BUILD_ON_THE_SELECTION {
        for on_handle in [false, true] {
            let (mut a, before) = picked(&ctx, tool, mode);
            let r = a.viewport_rect;
            // Edge Extend can't move along the edge itself (the new row
            // would be flat), so take the arrow furthest off its line.
            let ends = before.selection.edges.first().map(|e| {
                let at = points(&a);
                screen(&a, at[e.1 as usize]) - screen(&a, at[e.0 as usize])
            });
            let off_line = |by: Vec2| {
                let by = by.normalized();
                ends.map_or(0., |line| -(by.dot(line.normalized())).abs())
            };
            let (from, by) = if on_handle {
                let (_, start, end, _) = a
                    .handles(r)
                    .into_iter()
                    .filter(|h| h.1.distance(h.2) > 1.)
                    .max_by(|a, b| off_line(a.2 - a.1).total_cmp(&off_line(b.2 - b.1)))
                    .unwrap_or_else(|| panic!("{tool:?} has an arrow"));
                (end, (end - start).normalized() * 30.)
            } else {
                (r.left_top() + vec2(120., 120.), vec2(40., -30.))
            };
            drag(&mut a, &ctx, from, by);
            assert_ne!(
                a.editor.scene, before,
                "{tool:?} (on a handle: {on_handle}): {}",
                a.status
            );
            a.editor.scene.validate().unwrap();
            a.run(Command::Cancel);
            assert_eq!(a.editor.scene, before, "{tool:?}: {}", a.status);
        }
    }
}

/// PF-12, UIC-77: Edge Extend's Apply adds its row in place, which a click
/// used to do; the button is there from the start.
#[test]
fn edge_extend_apply_adds_the_row_in_place() {
    let ctx = Context::default();
    let (mut a, before) = picked(&ctx, Tool::EdgeExtend, Mode::Edge);
    let faces = |s: &operandi_core::Scene| s.active().unwrap().mesh.faces.len();
    a.run(Command::Apply);
    assert!(faces(&a.editor.scene) > faces(&before), "{}", a.status);
    a.run(Command::Drop);
    assert_eq!(a.editor.history.undo.len(), 1);
    a.run(Command::Undo);
    assert_eq!(
        a.editor.scene.active().unwrap().mesh,
        before.active().unwrap().mesh
    );
}

/// Extrude, Smooth Shift and Thicken still take typed values and Apply
/// without a click in the view.
#[test]
fn typed_values_and_apply_still_work() {
    let ctx = Context::default();
    for tool in [Tool::Extrude, Tool::SmoothShift, Tool::Thicken] {
        let (mut a, before) = picked(&ctx, tool, Mode::Polygon);
        let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
        if tool == Tool::Extrude {
            p.extent = DVec3::new(0., 0., 0.5);
            a.run(Command::ConfigureExtrude(p));
        } else {
            p.smooth_shift.offset = 0.5;
            a.run(Command::ConfigureSmoothShift(p.smooth_shift));
        }
        assert_eq!(a.editor.scene, before, "{tool:?}: typing waits for Apply");
        a.run(Command::Apply);
        assert_ne!(a.editor.scene, before, "{tool:?}: {}", a.status);
        assert_eq!(a.editor.history.undo.len(), 1, "{tool:?}");
    }
}
