//! Reset Falloff (FRS): the settings go back, the falloff is fitted to the
//! points the tool started from, and the tool and other falloffs stay.
use crate::tests::{box_app, draw, pointer};
use crate::*;
use operandi_core::{
    AirbrushFalloff, CylinderFalloff, FalloffShape, FalloffSymmetric, LassoFalloff, LassoStyle,
    LinearFalloff, MixMode, NoiseFalloff, RadialFalloff, ScreenFalloff, SelectionFalloff,
    VertexMapFalloff, VertexMapMode,
};
use std::collections::BTreeMap;

const SIZE: Vec2 = vec2(1440., 900.);
const LINE: &str = "Reset Falloff";
/// Far from the box, so a reset that doesn't fit again shows.
const AWAY: DVec3 = DVec3::new(9., 7., 5.);
const MOVE: DVec3 = DVec3::new(0., 0., 3.);

/// The box (2 across, round the origin) with every point selected.
fn app() -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Vertex));
    a.run(Command::Selection(SelectionOperation::All));
    a
}

/// A Linear falloff placed by hand, with every setting changed.
fn hand_placed() -> Falloff {
    LinearFalloff {
        start: AWAY,
        end: DVec3::NEG_X * 4.,
        shape: FalloffShape::EaseIn,
        symmetric: FalloffSymmetric::Start,
        world: true,
    }
    .into()
}

/// The box's own fit: full at its high X side.
fn fitted_linear() -> Falloff {
    LinearFalloff {
        start: DVec3::X,
        end: DVec3::NEG_X,
        ..Default::default()
    }
    .into()
}

fn set(a: &mut Operandi, falloff: Falloff) {
    a.run(Command::SpatialFalloff(Some(falloff)));
    assert_eq!(a.editor.spatial_falloff, Some(falloff), "{}", a.status);
}

fn points(a: &Operandi) -> Vec<DVec3> {
    a.editor.scene.active().unwrap().mesh.vertices.to_vec()
}

fn delta(a: &Operandi) -> DVec3 {
    a.editor.session.live.as_ref().unwrap().params.delta
}

fn preview_move(a: &mut Operandi, delta: DVec3) {
    let params = Parameters {
        delta,
        ..a.editor.session.live.as_ref().unwrap().params.clone()
    };
    a.run(Command::Preview(params));
}

/// FRS-10, 11, 14, 15, 21, 22: with a Move already made, one step resets and
/// refits; the mesh follows from the points the Move started from.
#[test]
fn the_mesh_follows_and_one_undo_brings_everything_back() {
    let mut a = app();
    let original = points(&a);
    set(&mut a, hand_placed());
    a.run(Command::SpatialFalloffMix(MixMode::Add));
    a.activate(Tool::Move);
    preview_move(&mut a, MOVE);
    let moved = points(&a);
    a.execute(LINE);
    assert_eq!(a.editor.spatial_falloff, Some(fitted_linear()));
    assert_eq!(a.editor.spatial_falloff_mix, MixMode::Multiply);
    assert_eq!(delta(&a), MOVE, "the tool keeps its number");
    for (now, was) in points(&a).into_iter().zip(&original) {
        let weight = if was.x > 0. { 1. } else { 0. };
        assert!(now.distance(*was + MOVE * weight) < 1e-9, "{was} -> {now}");
    }
    let reset = points(&a);

    a.run(Command::Undo);
    assert_eq!(a.editor.spatial_falloff, Some(hand_placed()));
    assert_eq!(a.editor.spatial_falloff_mix, MixMode::Add);
    assert_eq!((points(&a), delta(&a)), (moved, MOVE));
    a.run(Command::Redo);
    assert_eq!(a.editor.spatial_falloff, Some(fitted_linear()));
    assert_eq!((points(&a), delta(&a)), (reset, MOVE));

    preview_move(&mut a, DVec3::ZERO);
    assert_eq!(points(&a), original, "still the same Move");
}

/// FRS-22 after the drag is let go: fitted to where the drag began, which a
/// fit to the moved points would miss.
#[test]
fn a_released_drag_is_fitted_where_it_began() {
    let mut a = app();
    set(&mut a, hand_placed());
    a.activate(Tool::Move);
    preview_move(&mut a, DVec3::X * 5.);
    a.run(Command::CommitViewportTransformStep);
    assert!(!a.editor.session.live.as_ref().unwrap().applied);
    a.execute(LINE);
    assert_eq!(a.editor.spatial_falloff, Some(fitted_linear()));
    let far = points(&a).iter().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!((far - 6.).abs() < 1e-9, "full at the high side: {far}");
}

/// FRS-11, with FRS-21's fit for the ones that have a place. Screen and
/// Airbrush keep their center.
#[test]
fn every_type_goes_back_to_its_starting_settings() {
    let center = glam::DVec2::new(300., 200.);
    let cases: [(Falloff, Falloff); 9] = [
        (hand_placed(), fitted_linear()),
        (
            RadialFalloff {
                center: AWAY,
                size: AWAY,
                shape: FalloffShape::Smooth,
                world: true,
                solid_core: 0.5,
            }
            .into(),
            RadialFalloff::default().into(),
        ),
        (
            CylinderFalloff {
                center: AWAY,
                axis: 2,
                shape: FalloffShape::Smooth,
                ..Default::default()
            }
            .into(),
            CylinderFalloff::default().into(),
        ),
        (
            Falloff::Screen(ScreenFalloff {
                center,
                size: 90.,
                transparent: true,
            }),
            Falloff::Screen(ScreenFalloff {
                center,
                ..Default::default()
            }),
        ),
        (
            Falloff::Airbrush(AirbrushFalloff {
                center,
                size: 90.,
                strength: 0.9,
                transparent: true,
            }),
            Falloff::Airbrush(AirbrushFalloff {
                center,
                ..Default::default()
            }),
        ),
        (
            Falloff::Noise(NoiseFalloff {
                scale: 4.,
                world: true,
                ..Default::default()
            }),
            Falloff::Noise(NoiseFalloff::default()),
        ),
        (
            Falloff::Selection(SelectionFalloff {
                steps: 7,
                shape: FalloffShape::Linear,
            }),
            Falloff::Selection(SelectionFalloff {
                steps: 2,
                shape: FalloffShape::Smooth,
            }),
        ),
        (
            Falloff::VertexMap(VertexMapFalloff {
                mode: VertexMapMode::Component,
                index: 3,
            }),
            Falloff::VertexMap(VertexMapFalloff::default()),
        ),
        (
            Falloff::Lasso(LassoFalloff {
                style: LassoStyle::Circle,
                soft_border: 5.,
                world: false,
            }),
            Falloff::Lasso(LassoFalloff::default()),
        ),
    ];
    for (changed, starting) in cases {
        let mut a = app();
        set(&mut a, changed);
        a.execute(LINE);
        assert_eq!(a.editor.spatial_falloff, Some(starting), "{}", a.status);
    }
}

/// FRS-12: what was painted and the picked weight map stay.
#[test]
fn painted_weights_and_the_picked_map_survive() {
    let mut a = app();
    a.run(Command::NewWeightMap {
        name: "Mask".into(),
        value: Some(0.5),
    });
    set(
        &mut a,
        Falloff::Airbrush(AirbrushFalloff {
            strength: 0.9,
            ..Default::default()
        }),
    );
    let id = a.editor.scene.active().unwrap().id;
    let paint = vec![0.25; points(&a).len()];
    a.run(Command::FalloffStamps(BTreeMap::from([((0, id), paint)])));
    let painted = a.editor.falloff_stamps.clone();
    let selected = a.editor.scene.selection.clone();
    assert!(!painted.is_empty());
    a.execute(LINE);
    assert_eq!(
        a.editor.spatial_falloff,
        Some(Falloff::Airbrush(AirbrushFalloff::default()))
    );
    assert_eq!(a.editor.falloff_stamps, painted);
    assert_eq!(a.editor.selected_weight_map.as_deref(), Some("Mask"));
    assert_eq!(a.editor.scene.selection, selected);
}

/// FRS-13: only the chosen one of several is reset.
#[test]
fn only_the_chosen_falloff_is_reset() {
    let mut a = app();
    set(&mut a, hand_placed());
    let radial = Falloff::from(RadialFalloff {
        center: AWAY,
        ..Default::default()
    });
    let layers = vec![(radial, MixMode::Max), (Falloff::Invert, MixMode::Multiply)];
    a.run(Command::AddedFalloffs(layers.clone()));
    a.execute("Reset Falloff 2");
    assert_eq!(a.editor.spatial_falloff, Some(hand_placed()));
    let radial = (RadialFalloff::default().into(), MixMode::Multiply);
    assert_eq!(a.editor.added_falloffs, [radial, layers[1]]);
    a.run(Command::Undo);
    assert_eq!(a.editor.added_falloffs, layers);
    a.execute(LINE);
    assert_eq!(a.editor.spatial_falloff, Some(fitted_linear()));
    assert_eq!(a.editor.added_falloffs, layers);
}

/// FRS-01: Ctrl+D resets the tool and leaves the falloff alone.
#[test]
fn resetting_the_tool_leaves_the_falloff_alone() {
    let mut a = app();
    set(&mut a, hand_placed());
    a.activate(Tool::Move);
    preview_move(&mut a, MOVE);
    a.execute("Reset Tool Attributes");
    assert_eq!(delta(&a), DVec3::ZERO);
    assert_eq!(a.editor.spatial_falloff, Some(hand_placed()));
}

#[test]
fn nothing_to_reset_changes_nothing_and_says_why() {
    let mut a = app();
    let why = |a: &Operandi, line: &str| a.line_state(line).unwrap().unavailable;
    assert_eq!(why(&a, LINE).as_deref(), Some("No falloff is active"));
    set(&mut a, hand_placed());
    a.run(Command::AddedFalloffs(vec![(
        Falloff::Invert,
        MixMode::Multiply,
    )]));
    let mark = a.editor.history_mark();
    for line in ["Reset Falloff 2", "Reset Falloff 3"] {
        assert!(why(&a, line).is_some(), "{line}");
        a.execute(line);
    }
    assert_eq!(a.editor.spatial_falloff, Some(hand_placed()));
    assert!(!a.editor.recorded_since(mark));
    // An empty mesh has nothing to fit to: the settings go back in place.
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    set(&mut a, hand_placed());
    a.execute(LINE);
    let in_place = LinearFalloff {
        start: AWAY,
        end: DVec3::NEG_X * 4.,
        ..Default::default()
    };
    assert_eq!(a.editor.spatial_falloff, Some(in_place.into()));
}

/// The button is in the Falloff menu, and clicking it resets.
#[test]
fn the_falloff_menu_has_the_button() {
    let ctx = Context::default();
    let mut a = app();
    set(&mut a, hand_placed());
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let click = |at| {
        let press = [true, false].map(|down| pointer(at, down, Modifiers::NONE));
        [vec![Event::PointerMoved(at)], press.to_vec(), vec![]]
    };
    for events in click(a.layouts.mode_bar_rects["Falloff"].center()) {
        draw(&mut a, &ctx, SIZE, events);
    }
    assert!(a.layouts.mode_bar_rects.contains_key(LINE), "in the menu");

    // Clicked on its own: the menu also lists the falloffs of kits, which
    // tests running beside this one turn on, moving its rows.
    let ctx = Context::default();
    let frame = |a: &mut Operandi, events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            CentralPanel::default().show(ctx, |ui| a.reset_falloff_entry(ui));
        });
    };
    frame(&mut a, vec![]);
    for events in click(a.layouts.mode_bar_rects[LINE].center()) {
        frame(&mut a, events);
    }
    assert_eq!(a.editor.spatial_falloff, Some(fitted_linear()));
}
