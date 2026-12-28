//! The selection mode pointers: which one a 3D view shows, and what wins
//! over them.
use super::*;
use crate::input_devices::mode_pointer::ModePointer;
use crate::tests::{box_app, draw};
use eframe::egui::CursorIcon;

const SIZE: Vec2 = vec2(1440., 900.);

/// The box app in `mode`, drawn once so its view has a place.
fn app(mode: Mode, ctx: &Context) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(mode));
    draw(&mut a, ctx, SIZE, vec![]);
    a
}

/// The system pointer with the mouse resting at `at`.
fn icon_at(a: &mut Operandi, ctx: &Context, at: Pos2) -> CursorIcon {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![]).platform_output.cursor_icon
}

#[test]
fn component_modes_show_a_crosshair_and_item_modes_the_arrow() {
    for (mode, pointer) in [
        (Mode::Vertex, Some(ModePointer::Vertex)),
        (Mode::Edge, Some(ModePointer::Edge)),
        (Mode::Polygon, Some(ModePointer::Polygon)),
        (Mode::Item, None),
        (Mode::Center, None),
        (Mode::Pivot, None),
    ] {
        let ctx = Context::default();
        let mut a = app(mode, &ctx);
        assert_eq!(a.selection_mode_pointer(), pointer, "{mode:?}");
        let at = a.viewport_rect.center();
        let icon = if pointer.is_some() {
            CursorIcon::Crosshair
        } else {
            CursorIcon::Default
        };
        assert_eq!(icon_at(&mut a, &ctx, at), icon, "{mode:?}");
    }
}

/// A mode key changes the pointer at once, the mouse still.
#[test]
fn switching_mode_changes_the_pointer_without_moving_the_mouse() {
    let ctx = Context::default();
    let mut a = app(Mode::Item, &ctx);
    let at = a.viewport_rect.center();
    assert_eq!(icon_at(&mut a, &ctx, at), CursorIcon::Default);
    a.run(Command::Mode(Mode::Edge));
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(out.platform_output.cursor_icon, CursorIcon::Crosshair);
}

#[test]
fn outside_the_view_the_arrow_stays() {
    let ctx = Context::default();
    let mut a = app(Mode::Vertex, &ctx);
    let below = pos2(a.viewport_rect.center().x, SIZE.y - 2.);
    assert!(!a.viewport_rect.contains(below));
    assert_ne!(icon_at(&mut a, &ctx, below), CursorIcon::Crosshair);
}

/// A tool and Materials mode keep the arrow they had (MPT-Q01, MPT-Q02);
/// dropping the tool brings the crosshair back.
#[test]
fn a_tool_and_materials_mode_keep_the_arrow() {
    let ctx = Context::default();
    let mut a = app(Mode::Polygon, &ctx);
    a.execute("Move");
    assert!(a.any_tool_on());
    assert_eq!(a.selection_mode_pointer(), None);
    a.execute("Drop");
    assert_eq!(a.selection_mode_pointer(), Some(ModePointer::Polygon));
    a.toggle_tag_mode(false);
    assert!(a.tag_mode_active());
    assert_eq!(a.selection_mode_pointer(), None);
}

/// NC-29: the navigation pointer wins while its keys are held or its drag
/// runs; a selection drag keeps the crosshair.
#[test]
fn navigation_wins_and_a_selection_drag_keeps_the_crosshair() {
    let ctx = Context::default();
    let mut a = app(Mode::Vertex, &ctx);
    let at = a.viewport_rect.center();
    let gesture = |kind| {
        Some(input::Navigation {
            kind,
            start: at,
            last: at,
            modifiers: Modifiers::NONE,
            button: PointerButton::Primary,
        })
    };
    a.navigation = gesture(input::GestureKind::Navigate(input::NavigationKind::Pan));
    assert_eq!(a.selection_mode_pointer(), None);
    assert_eq!(icon_at(&mut a, &ctx, at), CursorIcon::Move);
    a.navigation = gesture(input::GestureKind::Lasso(vec![at], false));
    assert_eq!(a.selection_mode_pointer(), Some(ModePointer::Vertex));
    a.navigation = gesture(input::GestureKind::Select);
    assert_eq!(a.selection_mode_pointer(), Some(ModePointer::Vertex));
}
