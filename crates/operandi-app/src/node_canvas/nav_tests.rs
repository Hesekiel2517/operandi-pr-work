//! The Node View's navigation on the shared node canvas.
use super::nav::{CanvasNav, NavKind, SimpleNav};
use eframe::egui::{Modifiers, PointerButton, Vec2, vec2};

#[test]
fn simple_nav_leaves_every_drag_to_the_canvas() {
    let nav = SimpleNav::default();
    for button in [
        PointerButton::Primary,
        PointerButton::Middle,
        PointerButton::Secondary,
    ] {
        for mods in [Modifiers::NONE, Modifiers::ALT, Modifiers::SHIFT] {
            assert_eq!(nav.drag_kind(button, mods), None::<NavKind>);
        }
    }
    assert_eq!(nav.drag_zoom_factor(vec2(30., -12.)), 1.);
}

#[test]
fn simple_nav_wheel_zoom_matches_the_node_view() {
    let nav = SimpleNav::default();
    // update_board_view / update_graph_view: pinch * exp(scroll * 0.002).
    for (scroll, pinch) in [(0., 1.), (120., 1.), (-50., 1.), (0., 1.25), (40., 0.8)] {
        let want = pinch * (scroll * 0.002_f32).exp();
        assert!((nav.wheel_factor(scroll, pinch) - want).abs() < 1e-6);
    }
    assert_eq!(nav.wheel_factor(0., 1.), 1.);
}

/// A level's own navigation, as the Schematic's preset adapter will be:
/// it claims some drags and leaves the rest to the canvas.
struct PresetLike;

impl CanvasNav for PresetLike {
    fn drag_kind(&self, button: PointerButton, mods: Modifiers) -> Option<NavKind> {
        match (button, mods.alt, mods.ctrl, mods.shift) {
            (PointerButton::Middle, false, false, false) => Some(NavKind::Pan),
            (PointerButton::Middle, true, false, false) => Some(NavKind::PanVertical),
            (PointerButton::Primary, true, true, false) => Some(NavKind::Zoom),
            (PointerButton::Primary, false, false, true) => Some(NavKind::BoxZoom),
            _ => None,
        }
    }

    fn wheel_factor(&self, _scroll_y: f32, pinch: f32) -> f32 {
        pinch
    }

    fn drag_zoom_factor(&self, delta: Vec2) -> f32 {
        1. + delta.x * 0.01
    }
}

#[test]
fn a_level_can_pass_its_own_navigation_as_a_trait_object() {
    let nav: &dyn CanvasNav = &PresetLike;
    let alt = Modifiers::ALT;
    let ctrl_alt = Modifiers {
        alt: true,
        ctrl: true,
        ..Modifiers::NONE
    };
    let cases = [
        (PointerButton::Middle, Modifiers::NONE, Some(NavKind::Pan)),
        (PointerButton::Middle, alt, Some(NavKind::PanVertical)),
        (PointerButton::Primary, ctrl_alt, Some(NavKind::Zoom)),
        (
            PointerButton::Primary,
            Modifiers::SHIFT,
            Some(NavKind::BoxZoom),
        ),
        (PointerButton::Primary, Modifiers::NONE, None),
    ];
    for (button, mods, want) in cases {
        assert_eq!(nav.drag_kind(button, mods), want);
    }
    assert_eq!(nav.wheel_factor(30., 1.5), 1.5);
    assert!((nav.drag_zoom_factor(vec2(10., 0.)) - 1.1).abs() < 1e-6);
}

/// A read-only graph pans with any drag, over boxes too, since there is
/// nothing to move or wire (today's graph view).
#[test]
fn a_read_only_simple_nav_pans_with_every_drag() {
    let nav = SimpleNav::READ_ONLY;
    for button in [
        PointerButton::Primary,
        PointerButton::Middle,
        PointerButton::Secondary,
    ] {
        for mods in [Modifiers::NONE, Modifiers::ALT, Modifiers::SHIFT] {
            assert_eq!(nav.drag_kind(button, mods), Some(NavKind::Pan));
        }
    }
    assert_eq!(
        nav.wheel_factor(40., 1.),
        SimpleNav::default().wheel_factor(40., 1.)
    );
}
