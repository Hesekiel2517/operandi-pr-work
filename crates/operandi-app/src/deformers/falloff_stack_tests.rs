//! Greg, 2026-12-29: with two falloffs on, the second one had no handles in
//! the view; and Spikey refused a falloff once it was open.
use crate::tests::{box_app, draw, pointer};
use crate::tool_form::{ButtonAction, Item, ToolFields};
use crate::*;
use operandi_core::{LinearFalloff, MixMode, RadialFalloff};

const SIZE: Vec2 = vec2(1440., 900.);
/// How far a painted handle's centre may be from where the handle is.
const NEAR: f32 = 1.;
/// The largest shape that counts as a handle, not an outline.
const HANDLE_SIDE: f32 = 30.;

fn linear() -> LinearFalloff {
    LinearFalloff {
        start: DVec3::new(-1.5, 0., 0.),
        end: DVec3::new(1.5, 0., 0.),
        ..Default::default()
    }
}

/// Off to the side of the first falloff and the box, so nothing overlaps.
fn radial() -> RadialFalloff {
    RadialFalloff {
        center: DVec3::new(0., 1.2, 0.),
        size: DVec3::splat(0.6),
        ..Default::default()
    }
}

fn stack(a: &mut Operandi) {
    a.run(Command::SpatialFalloff(Some(linear().into())));
    a.run(Command::AddedFalloffs(vec![(
        radial().into(),
        MixMode::Multiply,
    )]));
    assert_eq!(a.falloff_layers().len(), 2, "{}", a.status);
}

/// Every handle of layer `layer`: its number and where it is on screen.
fn handles_of(a: &Operandi, layer: usize) -> Vec<(usize, Pos2)> {
    let r = a.viewport_rect;
    a.falloff_handles(r)
        .iter()
        .enumerate()
        .filter(|&(i, _)| a.falloff_handle_layer(i, r).unwrap().0 == layer)
        .map(|(i, &(p, _))| (i, a.camera.project(p, r).unwrap().0))
        .collect()
}

fn paints_a_handle(shape: &egui::Shape, at: Pos2) -> bool {
    let bounds = match shape {
        egui::Shape::Vec(shapes) => return shapes.iter().any(|s| paints_a_handle(s, at)),
        egui::Shape::Circle(_) | egui::Shape::Rect(_) => shape.visual_bounding_rect(),
        _ => return false,
    };
    bounds.center().distance(at) < NEAR && bounds.width() < HANDLE_SIDE
}

fn press_and_drag(a: &mut Operandi, ctx: &Context, from: Pos2, by: Vec2) {
    let none = Modifiers::NONE;
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, none)]);
    for part in [0.5, 1.] {
        draw(a, ctx, SIZE, vec![Event::PointerMoved(from + by * part)]);
    }
    draw(a, ctx, SIZE, vec![pointer(from + by, false, none)]);
}

fn second(a: &Operandi) -> RadialFalloff {
    match a.editor.added_falloffs[0].0 {
        Falloff::Radial(f) => f,
        other => panic!("{other:?}"),
    }
}

#[test]
fn both_falloffs_of_a_stack_paint_their_handles() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    stack(&mut a);
    draw(&mut a, &ctx, SIZE, vec![]);
    let shapes = draw(&mut a, &ctx, SIZE, vec![]).shapes;
    for layer in 0..2 {
        let handles = handles_of(&a, layer);
        assert!(handles.len() >= 2, "falloff {layer} has handles");
        // The first point is Start or Center; a size box shows edge-on in
        // some views, so it isn't asked for.
        let (_, at) = handles[0];
        assert!(
            shapes.iter().any(|s| paints_a_handle(&s.shape, at)),
            "falloff {layer} paints its first handle at {at:?}"
        );
    }
}

#[test]
fn dragging_the_second_falloffs_handle_moves_only_that_falloff_in_one_step() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    stack(&mut a);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (centre, at) = handles_of(&a, 1)[0];
    assert_eq!(a.falloff_hit(at, a.viewport_rect), Some(centre));
    let mark = a.editor.history_mark();
    press_and_drag(&mut a, &ctx, at, vec2(40., -30.));
    assert_eq!(a.editor.spatial_falloff, Some(linear().into()));
    let moved = second(&a);
    assert_ne!(moved.center, radial().center, "{}", a.status);
    assert_eq!(moved.size, radial().size);
    assert_eq!(a.editor.steps_since(mark), 1);
    assert!(a.run_ok(Command::Undo), "{}", a.status);
    assert_eq!(second(&a), radial());
    assert!(a.run_ok(Command::Redo), "{}", a.status);
    assert_eq!(second(&a), moved);
}

/// The first falloff's handles still work with a second one on.
#[test]
fn the_first_falloffs_handle_leaves_the_second_alone() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    stack(&mut a);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (_, at) = handles_of(&a, 0)[1];
    press_and_drag(&mut a, &ctx, at, vec2(40., -30.));
    assert_ne!(a.editor.spatial_falloff, Some(linear().into()));
    assert_eq!(second(&a), radial());
}

/// Draw in View belongs to the section it is in (FO-05).
#[test]
fn draw_in_view_on_the_second_section_draws_the_second_falloff() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    stack(&mut a);
    draw(&mut a, &ctx, SIZE, vec![]);
    let p = crate::falloff_panel::FalloffFields::params(&a).unwrap();
    let form = crate::falloff_panel::FalloffFields::form(&a, &p);
    let Item::Section { items, .. } = &form.items[1] else {
        panic!("the second falloff's section");
    };
    let run = items.iter().find_map(|i| match i {
        Item::Wide(b) if b.label == "Draw in View" => match &b.on {
            ButtonAction::Run(run) => Some(run),
            _ => None,
        },
        _ => None,
    });
    run.expect("Draw in View")(&mut a);
    let empty = a.viewport_rect.left_bottom() + vec2(120., -120.);
    press_and_drag(&mut a, &ctx, empty, vec2(60., 0.));
    assert_eq!(a.editor.spatial_falloff, Some(linear().into()));
    assert_ne!(second(&a), radial(), "{}", a.status);
}

/// With Spikey open and its spikes made, a press on a falloff's handle moves
/// the falloff and reshapes those spikes. It must not spike again.
#[test]
fn spikey_open_drags_a_falloff_handle_and_reshapes_its_spikes() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::ArmSpike);
    a.run(Command::ConfigureSpike(0.5));
    a.run(Command::Apply);
    assert!(a.editor.spike_result_live(), "{}", a.status);
    assert!(a.editor.open_tool_takes_falloff(), "the menu offers one");
    a.run(Command::SpatialFalloff(Some(linear().into())));
    // Large enough that every corner has some weight: a polygon with none
    // gets no spike, which would change the count checked below.
    let wide = RadialFalloff {
        size: DVec3::splat(4.),
        ..radial()
    };
    a.run(Command::AddedFalloffs(vec![(
        wide.into(),
        MixMode::Multiply,
    )]));
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.editor.scene.active().unwrap().mesh.clone();
    for layer in 0..2 {
        let (_, at) = handles_of(&a, layer)[0];
        let was = a.editor.scene.active().unwrap().mesh.vertices.clone();
        press_and_drag(&mut a, &ctx, at, vec2(60., -30.));
        let now = &a.editor.scene.active().unwrap().mesh;
        assert_eq!(now.faces.len(), before.faces.len(), "spiked again");
        assert_ne!(now.vertices, was, "falloff {layer}: {}", a.status);
        assert!(a.editor.spike_result_live());
    }
    a.run(Command::Undo);
    assert!(a.editor.scene.active().unwrap().mesh.faces.len() < before.faces.len());
}

/// Reset Falloff with Spikey open reshapes the spikes too, still in
/// Spikey's one undo step (UIC-78).
#[test]
fn reset_falloff_with_spikey_open_reshapes_its_spikes() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    let plain = a.editor.scene.active().unwrap().mesh.clone();
    a.run(Command::ArmSpike);
    a.run(Command::ConfigureSpike(0.5));
    a.run(Command::Apply);
    let wide = RadialFalloff {
        size: DVec3::splat(4.),
        ..radial()
    };
    a.run(Command::SpatialFalloff(Some(wide.into())));
    let before = a.editor.scene.active().unwrap().mesh.vertices.clone();
    a.execute("Reset Falloff");
    assert_ne!(a.editor.spatial_falloff, Some(wide.into()), "{}", a.status);
    assert_ne!(a.editor.scene.active().unwrap().mesh.vertices, before);
    a.run(Command::Undo);
    assert_eq!(a.editor.spatial_falloff, None);
    assert!(a.editor.scene.active().unwrap().mesh == plain);
}

/// TWF-03: where two falloffs' handles overlap, the first one added wins.
#[test]
fn the_falloff_added_first_wins_where_handles_overlap() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    a.run(Command::SpatialFalloff(Some(linear().into())));
    let on_the_end = RadialFalloff {
        center: linear().end,
        ..radial()
    };
    a.run(Command::AddedFalloffs(vec![(
        on_the_end.into(),
        MixMode::Multiply,
    )]));
    draw(&mut a, &ctx, SIZE, vec![]);
    let (end, at) = handles_of(&a, 0)[1];
    assert!(handles_of(&a, 1)[0].1.distance(at) < NEAR);
    assert_eq!(a.falloff_hit(at, a.viewport_rect), Some(end));
}

/// TWF-10: Add fits a Radial to the selection at once, in one undo step.
#[test]
fn an_added_radial_is_fitted_to_the_selection() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    a.run(Command::SpatialFalloff(Some(linear().into())));
    let mark = a.editor.history_mark();
    a.stack_falloff(radial().into());
    // The 2 m box: its middle, and half its extents.
    assert_eq!(second(&a).center, DVec3::ZERO);
    assert_eq!(second(&a).size, DVec3::ONE);
    assert_eq!(a.editor.steps_since(mark), 1);
    assert!(a.run_ok(Command::Undo), "{}", a.status);
    assert!(a.editor.added_falloffs.is_empty());
}

/// FO-17, FET-02: a tool that ignores the falloff starts with one on. Its
/// section is greyed with the reason, the view shows no handles for it, Esc
/// leaves it, and it is back for the next tool.
#[test]
fn a_tool_that_ignores_the_falloff_greys_it_and_keeps_it() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    stack(&mut a);
    a.activate(Tool::Mirror);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Mirror),
        "{}",
        a.status
    );
    let shapes = draw(&mut a, &ctx, SIZE, vec![]).shapes;
    let (_, at) = handles_of(&a, 0)[0];
    assert!(!shapes.iter().any(|s| paints_a_handle(&s.shape, at)));
    assert_eq!(a.falloff_hit(at, a.viewport_rect), None);
    assert!(!a.escape_clears_falloff());

    let p = crate::falloff_panel::FalloffFields::params(&a).unwrap();
    let form = crate::falloff_panel::FalloffFields::form(&a, &p);
    let mut rows = 0;
    for item in &form.items {
        let Item::Section { items, .. } = item else {
            continue;
        };
        for item in items {
            if let Item::Field(f) = item {
                rows += 1;
                let why = f.disabled_tip.as_deref();
                assert_eq!(why, Some("This tool ignores falloff"));
            }
        }
    }
    assert!(rows > 10, "{rows}");

    a.run(Command::Drop);
    a.activate(Tool::Move);
    assert!(a.editor.open_tool_takes_falloff(), "{}", a.status);
    assert_eq!(a.falloff_layers().len(), 2);
}

/// FET-10: with Bridge open and its bridge made, a press on the falloff's
/// handle moves the falloff and the bridge's rows. It must not bridge again
/// or pick polygons.
#[test]
fn bridge_open_drags_a_falloff_handle_and_moves_its_rows() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    // Two opposite sides of the box, joined through its middle.
    let mesh = a.editor.scene.active().unwrap().mesh.clone();
    let side = |x: f64| {
        (0..mesh.faces.len())
            .find(|&f| mesh.normal(f).x * x > 0.9)
            .unwrap() as u32
    };
    a.editor.scene.selection.faces = vec![side(1.), side(-1.)].into();
    a.run(Command::ArmBridge);
    a.run(Command::ConfigureBridge(operandi_core::BridgeParameters {
        segments: 4,
        ..Default::default()
    }));
    a.run(Command::Apply);
    assert!(a.editor.bridge_result_live(), "{}", a.status);
    assert!(a.editor.open_tool_takes_falloff(), "the menu offers one");
    // Longer than the box, so both sides have some weight.
    let long = LinearFalloff {
        start: DVec3::X * 1.5,
        end: DVec3::NEG_X * 3.,
        ..Default::default()
    };
    a.run(Command::SpatialFalloff(Some(long.into())));
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.editor.scene.active().unwrap().mesh.clone();
    let (_, at) = handles_of(&a, 0)[0];
    press_and_drag(&mut a, &ctx, at, vec2(40., -20.));
    let now = &a.editor.scene.active().unwrap().mesh;
    assert_ne!(a.editor.spatial_falloff, Some(long.into()), "{}", a.status);
    assert_eq!(now.faces.len(), before.faces.len(), "bridged again");
    assert_ne!(now.vertices, before.vertices, "{}", a.status);
    assert!(a.editor.bridge_result_live());
    a.run(Command::Undo);
    assert!(a.editor.scene.active().unwrap().mesh == mesh);
}

/// FET-14: with Edge Weight open, a press on the falloff's handle moves the
/// falloff and the weights follow; it must not count as a Weight drag.
#[test]
fn edge_weight_open_drags_a_falloff_handle_and_moves_its_weights() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    a.run(Command::Activate(Tool::EdgeCrease));
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.shift = 0.8;
    a.run(Command::Preview(p));
    let weights = |a: &Operandi| {
        let item = a.editor.scene.active().unwrap();
        item.mesh.attributes.vertex_weights.clone()
    };
    assert!(weights(&a).values().all(|&w| w == 0.8), "{}", a.status);
    let long = LinearFalloff {
        start: DVec3::X * 1.5,
        end: DVec3::NEG_X * 3.,
        ..Default::default()
    };
    a.run(Command::SpatialFalloff(Some(long.into())));
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = weights(&a);
    assert!(before.values().all(|&w| w > 0. && w < 0.8), "{before:?}");
    let (_, at) = handles_of(&a, 0)[0];
    press_and_drag(&mut a, &ctx, at, vec2(40., -20.));
    assert_ne!(a.editor.spatial_falloff, Some(long.into()), "{}", a.status);
    assert_ne!(weights(&a), before, "{}", a.status);
    let live = a.editor.session.live.as_ref().unwrap();
    assert_eq!(live.params.shift, 0.8, "the handle drag changed Weight");
}

/// FET-56: with Poly Haul open and a polygon hauled, a press on the falloff's
/// handle moves the falloff and the hauled corners follow; it must not start
/// another haul.
#[test]
fn poly_haul_open_drags_a_falloff_handle_and_moves_its_corners() {
    let ctx = Context::default();
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    let start = a.editor.scene.active().unwrap().mesh.clone();
    let top = (0..start.faces.len())
        .find(|&f| start.normal(f).y > 0.9)
        .unwrap() as u32;
    a.run(Command::Activate(Tool::PolyHaul));
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.poly_haul_mode = operandi_core::PolyHaulMode::Extrude;
    p.poly_haul_target = operandi_core::HaulTarget::Polygon(top);
    p.poly_haul_offset = 0.3;
    a.run(Command::Preview(p));
    let long = LinearFalloff {
        start: DVec3::X * 1.5,
        end: DVec3::NEG_X * 3.,
        ..Default::default()
    };
    a.run(Command::SpatialFalloff(Some(long.into())));
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.editor.scene.active().unwrap().mesh.clone();
    let (_, at) = handles_of(&a, 0)[0];
    press_and_drag(&mut a, &ctx, at, vec2(40., -20.));
    assert_ne!(a.editor.spatial_falloff, Some(long.into()), "{}", a.status);
    let now = &a.editor.scene.active().unwrap().mesh;
    assert_eq!(now.faces.len(), before.faces.len(), "hauled again");
    assert_ne!(now.vertices, before.vertices, "{}", a.status);
    a.run(Command::Drop);
    a.run(Command::Undo);
    assert!(a.editor.scene.active().unwrap().mesh == start);
}
