//! The selection mode pointers: which one a 3D view shows, and what wins
//! over them.
use super::*;
use crate::input_devices::mode_pointer::ModePointer;
use crate::tests::{box_app, draw};
use eframe::egui::CursorIcon;

const SIZE: Vec2 = vec2(1440., 900.);
/// The middle of the view's header buttons, below its top edge.
const HEADER_ROW: f32 = 12.;
/// How finely the header row is searched for a button.
const HEADER_STEP: f32 = 20.;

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

/// The buttons along the view's top edge are clicked, not picked through.
#[test]
fn a_button_over_the_view_shows_the_arrow() {
    let ctx = Context::default();
    let mut a = app(Mode::Polygon, &ctx);
    let r = a.viewport_rect;
    let mut arrows = 0;
    let mut x = r.left() + 4.;
    while x < r.center().x {
        let at = pos2(x, r.top() + HEADER_ROW);
        arrows += usize::from(icon_at(&mut a, &ctx, at) != CursorIcon::Crosshair);
        x += HEADER_STEP;
    }
    assert!(arrows > 0, "no header button showed the arrow");
    assert_eq!(icon_at(&mut a, &ctx, r.center()), CursorIcon::Crosshair);
}

/// A tool turns the mode's pointer off; dropping it brings the crosshair
/// back at once (MPT-11). Materials has its own mark (MPT-02).
#[test]
fn dropping_a_tool_brings_the_crosshair_back_and_materials_has_its_own_mark() {
    let ctx = Context::default();
    let mut a = app(Mode::Polygon, &ctx);
    a.execute("Move");
    assert!(a.any_tool_on());
    assert_eq!(a.selection_mode_pointer(), None);
    a.execute("Drop");
    assert_eq!(a.selection_mode_pointer(), Some(ModePointer::Polygon));
    a.toggle_tag_mode(false);
    assert!(a.tag_mode_active());
    assert_eq!(a.selection_mode_pointer(), Some(ModePointer::Material));
}

/// NC-29: the navigation pointer wins while its keys are held or its drag
/// runs; a selection drag keeps the crosshair.
#[test]
fn navigation_wins_and_a_selection_drag_keeps_the_crosshair() {
    let ctx = Context::default();
    let mut a = app(Mode::Vertex, &ctx);
    let at = a.viewport_rect.center();
    a.navigation = Some(input::Navigation {
        kind: input::GestureKind::Navigate(input::NavigationKind::Pan),
        start: at,
        last: at,
        modifiers: Modifiers::NONE,
        button: PointerButton::Primary,
    });
    assert_eq!(icon_at(&mut a, &ctx, at), CursorIcon::Move);
    a.navigation = None;
    let held = |pressed| Event::PointerButton {
        pos: at,
        pressed,
        modifiers: Modifiers::NONE,
        button: PointerButton::Secondary,
    };
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![held(true)]);
    let to = at + vec2(40., 30.);
    let out = draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    assert!(matches!(
        a.navigation.as_ref().map(|g| &g.kind),
        Some(input::GestureKind::Lasso(..))
    ));
    assert_eq!(out.platform_output.cursor_icon, CursorIcon::Crosshair);
}

/// MPT-08..10: with Move on, the tool pointer in empty space, the arrow on a
/// handle, no pointer during a drag, and the tool pointer after it.
#[test]
fn a_tool_shows_its_pointer_the_arrow_on_handles_and_hides_during_a_drag() {
    for mode in [Mode::Polygon, Mode::Item] {
        let ctx = Context::default();
        let mut a = app(mode, &ctx);
        a.execute("Move");
        draw(&mut a, &ctx, SIZE, vec![]);
        let r = a.viewport_rect;
        let empty = r.left_center() + vec2(60., 60.);
        assert!(!a.on_a_tool_handle(empty, r));
        assert_eq!(icon_at(&mut a, &ctx, empty), CursorIcon::Crosshair);
        // On the arrows, but clear of the centre square.
        let (_, _, tip, _) = a.handles(r)[0].clone();
        assert!(a.on_a_tool_handle(tip, r), "{mode:?}");
        assert_eq!(icon_at(&mut a, &ctx, tip), CursorIcon::Default);

        let button = |at, pressed| Event::PointerButton {
            pos: at,
            pressed,
            modifiers: Modifiers::NONE,
            button: PointerButton::Primary,
        };
        draw(&mut a, &ctx, SIZE, vec![button(tip, true)]);
        let to = tip + vec2(40., 10.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
        let out = draw(&mut a, &ctx, SIZE, vec![]);
        assert_eq!(out.platform_output.cursor_icon, CursorIcon::None);
        draw(&mut a, &ctx, SIZE, vec![button(to, false)]);
        assert_eq!(icon_at(&mut a, &ctx, empty), CursorIcon::Crosshair);
        // A press that hasn't moved doesn't hide the pointer. It brought the
        // handle to the mouse (Automatic), so the arrow shows.
        draw(&mut a, &ctx, SIZE, vec![button(empty, true)]);
        let out = draw(&mut a, &ctx, SIZE, vec![]);
        assert!(a.on_a_tool_handle(empty, a.viewport_rect));
        assert_eq!(out.platform_output.cursor_icon, CursorIcon::Default);
    }
}

/// The modes nobody has measured a tool in keep the arrow (MPT-Q02).
#[test]
fn a_tool_in_an_unmeasured_mode_keeps_the_arrow() {
    let ctx = Context::default();
    let mut a = app(Mode::Vertex, &ctx);
    a.execute("Move");
    let empty = a.viewport_rect.left_center() + vec2(60., 60.);
    assert_eq!(icon_at(&mut a, &ctx, empty), CursorIcon::Default);
}
