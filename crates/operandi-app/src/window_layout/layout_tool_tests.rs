//! LSW-20 to LSW-28, LSW-64: switching layouts with a tool on.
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

/// LSW-20, LSW-25: every tool stays on, with what was dragged so far,
/// through every shipped layout and back; the switch is no undo step and
/// the next change edits the same result.
#[test]
fn lsw25_every_tool_stays_on_and_goes_on() {
    crate::layouts::ship_paint_layout_in_tests();
    let ctx = Context::default();
    theme::install(&ctx);
    let mut tried = 0;
    let mut failures = Vec::new();
    for tool in Tool::ALL {
        let Some(mut a) = with_tool(&ctx, tool) else {
            continue;
        };
        let before = state(&a);
        tried += 1;
        for name in ["UV", "Animate", "Paint", "Model"] {
            switch(&mut a, &ctx, name);
            if state(&a) != before {
                failures.push(format!("{tool:?} changed in {name}: {}", a.status));
                break;
            }
        }
        // The next change does what it does without a switch.
        if let Some((_, step)) = drag_step(tool) {
            let base = a.editor.session.live.as_ref().unwrap().base.clone();
            let mut stayed = with_tool(&ctx, tool).unwrap();
            for a in [&mut a, &mut stayed] {
                let mut params = a.editor.session.live.as_ref().unwrap().params.clone();
                step(&mut params, 2.);
                let _ = a.run_ok(Command::Preview(params));
            }
            let live = a.editor.session.live.as_ref();
            if state(&a) != state(&stayed)
                || a.status != stayed.status
                || live.is_none_or(|live| live.base != base)
            {
                failures.push(format!("{tool:?} didn't go on: {}", a.status));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(tried > 40, "{tried} tools started");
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

/// LSW-27: a layout that opens in Items does to the tool what a click on
/// the Items button does: the result is finished and the tool stays on.
#[test]
fn lsw27_a_layout_that_sets_items_acts_like_the_items_button() {
    let ctx = Context::default();
    for tool in [Tool::Bevel, Tool::EdgeBevel, Tool::LoopSlice, Tool::Move] {
        let mut by_hand = with_tool(&ctx, tool).unwrap();
        let result = by_hand.editor.scene.active().unwrap().mesh.clone();
        by_hand.click_mode(Mode::Item);
        let mut a = with_tool(&ctx, tool).unwrap();
        a.layouts
            .find_mut("UV")
            .and_then(|entry| entry.shipped.as_mut())
            .unwrap()
            .open_command = Some("Items".into());
        switch(&mut a, &ctx, "UV");
        assert_eq!(a.editor.scene.selection.mode, Mode::Item, "{}", a.status);
        assert!(state(&a) == state(&by_hand), "{tool:?}: {}", a.status);
        assert_eq!(live_tool(&a), Some(tool), "{}", a.status);
        assert!(
            a.editor.scene.active().unwrap().mesh == result,
            "{tool:?} lost its result"
        );
        // The command by itself, as its key runs it, drops the tool.
        a.execute("Items");
        assert_eq!(live_tool(&a), None);
    }
}

fn live_tool(a: &Operandi) -> Option<Tool> {
    a.editor.session.live.as_ref().map(|l| l.tool)
}

fn faces(a: &Operandi) -> usize {
    a.editor.scene.active().unwrap().mesh.faces.len()
}

/// LSW-26, 28, 29: the Items button finishes any tool's result as one undo
/// step, changes the mode as the next, and touches no mesh; the key does
/// the same and drops the tool.
#[test]
fn lsw26_the_items_button_finishes_the_result_and_changes_no_mesh() {
    let ctx = Context::default();
    let mut kept = Vec::new();
    for tool in Tool::ALL {
        let Some(mut a) = with_tool(&ctx, tool) else {
            continue;
        };
        let mut key = with_tool(&ctx, tool).unwrap();
        let before = a.editor.scene.active().unwrap().mesh.clone();
        a.click_mode(Mode::Item);
        frames(&mut a, &ctx, 2);
        if !key.run_ok(Command::Mode(Mode::Item)) {
            // A result it can't finish (this Twist Bevel): both refuse.
            assert_eq!(
                a.editor.scene.selection.mode,
                key.editor.scene.selection.mode
            );
            assert_eq!(live_tool(&a), Some(tool));
            continue;
        }
        assert!(!key.editor.session.has_active_task(), "{tool:?}");
        assert_eq!(a.editor.scene.selection.mode, Mode::Item, "{tool:?}");
        assert!(
            a.editor.scene.active().unwrap().mesh == before,
            "{tool:?} changed the mesh"
        );
        assert_eq!(a.editor.history.undo.len(), key.editor.history.undo.len());
        if live_tool(&a).is_some() {
            kept.push(tool);
        }
        // Dropped or on, nothing was done since: the selection comes back.
        a.run(Command::Drop);
        assert!(a.editor.scene == key.editor.scene, "{tool:?}");
    }
    for tool in [
        Tool::Move,
        Tool::Rotate,
        Tool::Scale,
        Tool::Bevel,
        Tool::EdgeBevel,
        Tool::LoopSlice,
        Tool::EdgeSlice,
        Tool::PolygonSlice,
        Tool::Mirror,
        Tool::Box,
        Tool::UvRelax,
        Tool::UvUnwrap,
    ] {
        assert!(kept.contains(&tool), "{tool:?} not in {kept:?}");
    }
}

/// LSW-26, 28: after the button the next drag with Polygon Bevel bevels the
/// whole mesh, the polygon picked before stays picked, a typed value alone
/// changes nothing, and undo goes back one result at a time.
#[test]
fn lsw26_the_next_bevel_drag_starts_a_new_one_on_the_whole_mesh() {
    let ctx = Context::default();
    let mut a = with_tool(&ctx, Tool::Bevel).unwrap();
    let picked = a.editor.scene.selection.faces.clone();
    let first = faces(&a);
    a.click_mode(Mode::Item);
    frames(&mut a, &ctx, 2);
    assert!(a.editor.is_armed(), "{}", a.status);
    let mut typed = a.editor.session.live.as_ref().unwrap().params.clone();
    typed.shift = 0.3;
    assert!(a.run_ok(Command::Preview(typed)), "{}", a.status);
    assert_eq!(faces(&a), first);
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(60., -40.));
    assert_eq!(live_tool(&a), Some(Tool::Bevel), "{}", a.status);
    let bevelled = a.editor.scene.active().unwrap().mesh.clone();
    assert!(bevelled.faces.len() > first, "{}", a.status);
    a.run(Command::Drop);
    assert_eq!(a.editor.scene.selection.mode, Mode::Item);
    assert_eq!(a.editor.scene.selection.faces, picked);
    a.run(Command::Undo);
    assert_eq!(faces(&a), first);
    assert_eq!(a.editor.scene.selection.mode, Mode::Item);
    assert_eq!(a.editor.scene.selection.faces, picked);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.selection.mode, Mode::Polygon);
    assert_eq!(faces(&a), first);
    a.run(Command::Undo);
    assert_eq!(faces(&a), 16);
    for _ in 0..3 {
        a.run(Command::Redo);
    }
    assert!(a.editor.scene.active().unwrap().mesh == bevelled);
}

/// Cancel right after the button leaves the finished result and the
/// earlier selection as they were.
#[test]
fn cancel_after_the_items_button_changes_nothing() {
    let ctx = Context::default();
    for tool in [Tool::Bevel, Tool::EdgeBevel, Tool::Move, Tool::LoopSlice] {
        let mut a = with_tool(&ctx, tool).unwrap();
        let mut dropped = a.editor.clone();
        dropped.dispatch(Command::Mode(Mode::Item)).unwrap();
        a.click_mode(Mode::Item);
        a.run(Command::Cancel);
        assert_eq!(live_tool(&a), None, "{tool:?}");
        assert!(a.editor.scene == dropped.scene, "{tool:?}");
    }
}

/// LSW-26, 29: Edge Bevel in Items mode takes every edge, and back in
/// Edges the edge picked before.
#[test]
fn lsw26_edge_bevel_takes_every_edge_in_items_and_the_picked_one_after() {
    let ctx = Context::default();
    let mut a = with_tool(&ctx, Tool::EdgeBevel).unwrap();
    let picked = a.editor.scene.selection.edges.clone();
    a.click_mode(Mode::Item);
    let taken = |a: &Operandi| {
        let live = a.editor.session.live.as_ref().unwrap();
        live.base.selection.edges.len()
    };
    assert!(taken(&a) > 20, "every edge between two polygons");
    a.click_mode(Mode::Edge);
    assert_eq!(live_tool(&a), Some(Tool::EdgeBevel), "{}", a.status);
    assert_eq!(taken(&a), picked.len());
    assert_eq!(a.editor.scene.selection.edges, picked);
}

/// LSW-26, 29: Move goes on with the item in Items mode, and with the
/// polygon picked before once Polygons is clicked.
#[test]
fn lsw29_move_goes_on_with_the_item_and_then_the_picked_polygon() {
    let ctx = Context::default();
    let mut a = with_tool(&ctx, Tool::Move).unwrap();
    let mesh = a.editor.scene.active().unwrap().mesh.clone();
    let place = a.editor.scene.active().unwrap().transform.clone();
    let click = |a: &mut Operandi| {
        let point = DVec3::ZERO;
        assert!(a.run_ok(Command::ToolClick { point, plane: 1 }));
    };
    let step = |a: &mut Operandi| {
        let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
        p.delta = DVec3::Y;
        assert!(a.run_ok(Command::Preview(p)), "{}", a.status);
    };
    a.click_mode(Mode::Item);
    click(&mut a);
    step(&mut a);
    assert!(a.editor.scene.active().unwrap().mesh == mesh);
    assert!(a.editor.scene.active().unwrap().transform != place);
    a.click_mode(Mode::Polygon);
    assert_eq!(live_tool(&a), Some(Tool::Move), "{}", a.status);
    let place = a.editor.scene.active().unwrap().transform.clone();
    click(&mut a);
    step(&mut a);
    assert!(a.editor.scene.active().unwrap().mesh != mesh);
    assert!(a.editor.scene.active().unwrap().transform == place);
}

/// LSW-26: after the button the next Cube drag makes a second cube in the
/// same mesh, and the Pen's next click starts a second polygon.
#[test]
fn lsw26_cube_and_pen_start_a_second_shape_in_the_same_mesh() {
    let ctx = Context::default();
    let mut a = launch(&data_root(), &ctx);
    frames(&mut a, &ctx, 3);
    a.activate(Tool::Box);
    frames(&mut a, &ctx, 1);
    let c = a.viewport_rect.center();
    drag(&mut a, &ctx, c, c + vec2(80., 60.));
    let (first, items) = (faces(&a), a.editor.scene.items.len());
    assert!(first > 0);
    a.click_mode(Mode::Item);
    frames(&mut a, &ctx, 1);
    assert_eq!(live_tool(&a), Some(Tool::Box), "{}", a.status);
    drag(&mut a, &ctx, c - vec2(90., 60.), c - vec2(30., 20.));
    assert_eq!(faces(&a), 2 * first, "{}", a.status);
    assert_eq!(a.editor.scene.items.len(), items);

    let mut a = half_drawn(&ctx);
    for (mode, before) in [(Mode::Item, 1), (Mode::Edge, 2), (Mode::Vertex, 3)] {
        a.click_mode(mode);
        assert_eq!((pen_points(&a), faces(&a)), (0, before), "{}", a.status);
        assert!(a.editor.session.pen_draft.is_some(), "{}", a.status);
        for x in 0..3 {
            let point = DVec3::new((3 * before + x) as f64, (x % 2) as f64, 0.);
            assert!(a.run_ok(Command::PenCapture(point)), "{}", a.status);
        }
    }
    a.run(Command::Drop);
    assert_eq!(faces(&a), 4, "{}", a.status);
}

/// LSW-34 to 37: straight between Polygons, Edges and Vertices the rule is
/// the same: the handles go, the next drag moves what the new mode has
/// selected (all points when nothing is), and undo goes step by step.
#[test]
fn lsw35_move_goes_on_in_edges_and_vertices() {
    let ctx = Context::default();
    for to in [Mode::Edge, Mode::Vertex, Mode::Polygon] {
        let mut a = with_tool(&ctx, Tool::Move).unwrap();
        let from = a.editor.scene.selection.mode;
        if from == to {
            continue;
        }
        let first = a.editor.scene.active().unwrap().mesh.clone();
        a.click_mode(to);
        frames(&mut a, &ctx, 2);
        assert_eq!(live_tool(&a), Some(Tool::Move), "{to:?}: {}", a.status);
        assert!(a.editor.is_armed(), "the handles are gone until a click");
        let c = a.viewport_rect.center();
        drag(&mut a, &ctx, c, c + vec2(70., 0.));
        assert!(!a.editor.is_armed());
        let moved = a.editor.scene.active().unwrap().mesh.clone();
        let points = first.vertices.iter().zip(&moved.vertices);
        assert!(points.clone().all(|(was, now)| was != now), "{to:?}");
        a.run(Command::Undo);
        assert!(a.editor.scene.active().unwrap().mesh == first);
        assert_eq!(a.editor.scene.selection.mode, to);
        a.run(Command::Undo);
        assert_eq!(a.editor.scene.selection.mode, from, "{}", a.status);
        assert!(a.editor.scene.active().unwrap().mesh == first);
    }
}

/// LSW-38: Smooth and UV Relax stay on; the button changes nothing and the
/// next click works once more on the kept result.
#[test]
fn lsw38_smooth_works_once_more_at_the_next_click() {
    let ctx = Context::default();
    let mut a = with_tool(&ctx, Tool::Smooth).unwrap();
    let vertices = &mut a.editor;
    vertices.dispatch(Command::Drop).unwrap();
    vertices.scene.active_mut().unwrap().mesh.vertices[12].z += 1.;
    vertices.synchronize_identities().unwrap();
    a.activate(Tool::Smooth);
    let once = a.editor.scene.active().unwrap().mesh.clone();
    for mode in [Mode::Edge, Mode::Item] {
        let mut a = Operandi {
            editor: a.editor.clone(),
            ..launch(&data_root(), &ctx)
        };
        a.click_mode(mode);
        frames(&mut a, &ctx, 2);
        assert_eq!(live_tool(&a), Some(Tool::Smooth), "{}", a.status);
        assert!(a.editor.scene.active().unwrap().mesh == once);
        let point = DVec3::ZERO;
        assert!(a.run_ok(Command::ToolClick { point, plane: 1 }));
        assert!(a.editor.scene.active().unwrap().mesh != once, "{mode:?}");
        a.run(Command::Drop);
        a.run(Command::Undo);
        assert!(a.editor.scene.active().unwrap().mesh == once, "{mode:?}");
    }
}
