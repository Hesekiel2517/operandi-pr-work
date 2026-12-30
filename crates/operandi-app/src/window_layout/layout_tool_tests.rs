//! LSW-20 to LSW-27, LSW-64: switching layouts with a tool on.
use crate::layouts::stays_on_across_a_switch;
use crate::layouts_tests::{data_root, frames, launch};
use crate::tests::{draw, pointer};
use crate::tool_speed_guard_tests::{drag_step, grid};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn switch(a: &mut Operandi, ctx: &Context, name: &str) {
    a.execute(&format!("layout.restore {name}"));
    frames(a, ctx, 2);
    assert_eq!(a.layouts.current, name, "{}", a.status);
}

/// `tool` on part of a small grid, dragged a little where it has a drag.
/// `None` for one that doesn't start on this scene.
fn with_tool(ctx: &Context, tool: Tool) -> Option<Operandi> {
    const N: u32 = 4;
    let drag = drag_step(tool);
    let mode = drag.map_or(Mode::Polygon, |(mode, _)| mode);
    let mut a = launch(&data_root(), ctx);
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = grid(N).into();
    a.frame(false);
    a.run(Command::Mode(mode));
    let selection = &mut a.editor.scene.selection;
    match mode {
        Mode::Edge if tool == Tool::EdgeExtend => selection.edges = vec![(2, 3)].into(),
        Mode::Edge => selection.edges = vec![(12, 13)].into(),
        Mode::Vertex => selection.vertices = vec![12].into(),
        _ => selection.faces = vec![5, 6].into(),
    }
    frames(&mut a, ctx, 2);
    a.activate(tool);
    let params = a.editor.session.live.as_ref()?.params.clone();
    if let Some((_, step)) = drag {
        let mut params = params;
        step(&mut params, 1.);
        // Some need more of a drag than the first step; they stay as started.
        let _ = a.run_ok(Command::Preview(params));
    }
    frames(&mut a, ctx, 2);
    Some(a)
}

/// Hover, press, drag to `to` over two frames, release.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    for events in [
        vec![Event::PointerMoved(from)],
        vec![pointer(from, true, Modifiers::NONE)],
        vec![Event::PointerMoved(from + (to - from) / 2.)],
        vec![Event::PointerMoved(to)],
        vec![pointer(to, false, Modifiers::NONE)],
        vec![],
    ] {
        draw(a, ctx, SIZE, events);
    }
}

/// The tool, its amounts, the mesh, the selection and the undo steps.
fn state(a: &Operandi) -> impl PartialEq + use<> {
    let live = a.editor.session.live.as_ref();
    (
        live.map(|l| (l.tool, format!("{:?}", l.params))),
        a.editor.scene.active().unwrap().mesh.clone(),
        a.editor.scene.selection.clone(),
        a.editor.history.undo.len(),
    )
}

/// LSW-20, LSW-25: a measured tool stays on, with what was dragged so far,
/// through every shipped layout and back; the switch is no undo step and
/// the next change edits the same result. The others weren't measured
/// (LSW-Q3): they still ask to be dropped first and nothing changes.
#[test]
fn lsw25_measured_tools_stay_on_and_others_ask_first() {
    crate::layouts::ship_paint_layout_in_tests();
    let ctx = Context::default();
    theme::install(&ctx);
    let (mut kept, mut refused) = (0, 0);
    let mut failures = Vec::new();
    for tool in Tool::ALL {
        let Some(mut a) = with_tool(&ctx, tool) else {
            continue;
        };
        let before = state(&a);
        if !stays_on_across_a_switch(tool) {
            refused += 1;
            a.execute("layout.restore UV");
            frames(&mut a, &ctx, 2);
            if a.layouts.current != "Model" || state(&a) != before {
                failures.push(format!("{tool:?} was not refused cleanly: {}", a.status));
            }
            continue;
        }
        kept += 1;
        for name in ["UV", "Animate", "Paint", "Model"] {
            switch(&mut a, &ctx, name);
            if state(&a) != before {
                failures.push(format!("{tool:?} changed in {name}: {}", a.status));
                break;
            }
        }
        // Tweak has no value to change; it goes on with a press in the view.
        if let Some((_, step)) = drag_step(tool).filter(|_| tool != Tool::Tweak) {
            let undo = a.editor.history.undo.len();
            let live = a.editor.session.live.clone().unwrap();
            let mut params = live.params.clone();
            step(&mut params, 2.);
            let went_on = a.run_ok(Command::Preview(params));
            let now = a.editor.session.live.as_ref();
            if !went_on
                || now.is_none_or(|now| now.tool != tool || now.base != live.base)
                || a.editor.history.undo.len() != undo
            {
                failures.push(format!("{tool:?} didn't go on: {}", a.status));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(kept >= 7 && refused > 30, "{kept} kept, {refused} refused");
}

fn pen_points(a: &Operandi) -> usize {
    let draft = a.editor.session.pen_draft.as_ref();
    draft.map_or(0, |d| d.points().len())
}

fn half_drawn(ctx: &Context) -> Operandi {
    let mut a = launch(&data_root(), ctx);
    a.run(Command::NewMesh);
    a.run(Command::Mode(Mode::Polygon));
    frames(&mut a, ctx, 2);
    a.start_interactive_pen();
    for point in [DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.)] {
        assert!(a.run_ok(Command::PenCapture(point)), "{}", a.status);
    }
    a
}

/// LSW-21: a half-drawn Pen polygon goes on: the next click adds to it and
/// Undo takes one point at a time.
#[test]
fn lsw21_a_half_drawn_pen_polygon_goes_on_after_a_switch() {
    crate::layouts::ship_paint_layout_in_tests();
    let ctx = Context::default();
    let mut a = half_drawn(&ctx);
    for name in ["UV", "Animate", "Paint", "Model"] {
        switch(&mut a, &ctx, name);
        assert_eq!(pen_points(&a), 3, "{name}: {}", a.status);
    }
    assert!(a.run_ok(Command::PenCapture(DVec3::Y)), "{}", a.status);
    assert_eq!(pen_points(&a), 4);
    a.run(Command::Undo);
    a.run(Command::Undo);
    assert_eq!(pen_points(&a), 2);
}

/// LSW-22: a layout that changes the selection mode when it opens ends the
/// polygon first, with the points it has.
#[test]
fn lsw22_a_layout_that_changes_the_mode_ends_the_pen_polygon() {
    let ctx = Context::default();
    let mut a = half_drawn(&ctx);
    a.layouts
        .find_mut("UV")
        .and_then(|entry| entry.shipped.as_mut())
        .unwrap()
        .open_command = Some("Items".into());
    let faces = |a: &Operandi| -> usize {
        let items = a.editor.scene.items.iter();
        items.map(|item| item.mesh.faces.len()).sum()
    };
    assert_eq!(faces(&a), 0);
    switch(&mut a, &ctx, "UV");
    assert_eq!(a.editor.scene.selection.mode, Mode::Item, "{}", a.status);
    assert_eq!((pen_points(&a), faces(&a)), (0, 1));
    // LSW-23: the mode isn't put back, and the polygon is one undo step.
    switch(&mut a, &ctx, "Model");
    assert_eq!(a.editor.scene.selection.mode, Mode::Item);
    assert_eq!(faces(&a), 1);
}

/// LSW-25: a Cube drawn flat gets its height from the next drag, also with
/// a switch in between.
#[test]
fn lsw25_a_flat_cube_gets_its_height_after_a_switch() {
    let ctx = Context::default();
    let mut a = launch(&data_root(), &ctx);
    frames(&mut a, &ctx, 3);
    a.activate(Tool::Box);
    frames(&mut a, &ctx, 1);
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(80., 60.));
    let flat = a.editor.session.live.clone().expect("the tool stays on");
    let drawn = a.editor.scene.clone();
    assert_ne!(drawn, flat.base, "drew a base");
    switch(&mut a, &ctx, "UV");
    switch(&mut a, &ctx, "Model");
    frames(&mut a, &ctx, 2);
    assert_eq!(a.editor.scene, drawn);
    let from = a.viewport_rect.center() + vec2(40., 30.);
    drag(&mut a, &ctx, from, from - vec2(0., 80.));
    let live = a.editor.session.live.as_ref().expect("the tool stays on");
    assert_eq!((live.tool, &live.base), (Tool::Box, &flat.base));
    let flat_axes = |size: DVec3| size.to_array().iter().filter(|s| **s == 0.).count();
    assert_eq!(flat_axes(flat.params.size), 1);
    assert_eq!(flat_axes(live.params.size), 0, "{}", a.status);
}

/// LSW-26, LSW-27: a layout that opens in Items does to the tool what
/// choosing Items by hand does, and keeps the result. (Ours then drops the
/// tool, by hand too: LSW-Q1.)
#[test]
fn lsw27_a_layout_that_sets_items_acts_like_choosing_items() {
    let ctx = Context::default();
    for tool in [Tool::Bevel, Tool::EdgeBevel, Tool::LoopSlice, Tool::Move] {
        let mut by_hand = with_tool(&ctx, tool).unwrap();
        let result = by_hand.editor.scene.active().unwrap().mesh.clone();
        by_hand.execute("Items");
        let mut a = with_tool(&ctx, tool).unwrap();
        a.layouts
            .find_mut("UV")
            .and_then(|entry| entry.shipped.as_mut())
            .unwrap()
            .open_command = Some("Items".into());
        switch(&mut a, &ctx, "UV");
        assert_eq!(a.editor.scene.selection.mode, Mode::Item, "{}", a.status);
        assert!(state(&a) == state(&by_hand), "{tool:?}: {}", a.status);
        assert!(
            a.editor.scene.active().unwrap().mesh == result,
            "{tool:?} lost its result"
        );
    }
}
