//! The egui side: `show` takes the rest of the panel, turns this frame's
//! input into a `PointerFrame`, steps the gesture and draws.
use super::events::CanvasEvent;
use super::geometry::{Hits, ScreenGeometry};
use super::gesture::{CanvasState, PointerFrame, Preview, StepInput};
use super::model::{CanvasModel, PortRef};
use super::nav::CanvasNav;
use super::paint::{Overlay, paint};
use super::style::{CanvasStyle, KeyFocus};
use super::view::{CanvasView, Transform};
use eframe::egui::{Key, PointerButton, Response, Sense, Ui};

/// What a level hands the canvas each frame.
pub(crate) struct CanvasInput<'a> {
    pub model: &'a CanvasModel,
    pub style: &'a CanvasStyle,
    pub nav: &'a dyn CanvasNav,
    /// Whether a wire from the first port may end on the second (NE-08).
    pub accepts: &'a dyn Fn(&PortRef, &PortRef) -> bool,
}

/// What the canvas reports back.
pub(crate) struct CanvasOutput {
    pub response: Response,
    pub events: Vec<CanvasEvent>,
    /// Everything under the pointer, for the level's hover highlight and
    /// tooltips; empty when the pointer is elsewhere.
    pub hover: Hits,
    /// This frame's page-to-screen transform, after the view changed.
    pub transform: Transform,
}

/// Shows the canvas in the rest of `ui`.
pub(crate) fn show(
    ui: &mut Ui,
    state: &mut CanvasState,
    view: &mut CanvasView,
    input: &CanvasInput,
) -> CanvasOutput {
    let (panel, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let takes_focus = input.style.keys == KeyFocus::HoveredOrFocused;
    if takes_focus && (response.clicked() || response.drag_started()) {
        // Keys follow the canvas the user last touched (the Schematic).
        response.request_focus();
    }
    let frame = pointer_frame(ui, &response);
    let cx = StepInput {
        model: input.model,
        style: input.style,
        nav: input.nav,
        accepts: input.accepts,
        panel,
    };
    let events = state.step(view, &cx, &frame);
    let transform = view.transform(panel, input.style.anchor);
    let mut geo = ScreenGeometry::new(input.model, input.style, &transform);
    let preview = state.preview();
    if let (Preview::Move { id, to }, true) = (&preview, input.style.preview_move) {
        geo = geo.with_moved(id, *to);
    }
    let hover = frame
        .pos
        .filter(|_| frame.hovered)
        .map(|p| geo.hits(p))
        .unwrap_or_default();
    let overlay = overlay(&geo, input, &preview, &hover);
    paint(&ui.painter_at(panel), &geo, input.style, &overlay);
    CanvasOutput {
        response,
        events,
        hover,
        transform,
    }
}

/// This frame's input as the gesture sees it. egui ends a drag as
/// stopped both on release and on its own Escape; today's editors treat
/// both as letting go, and so does the canvas (Escape cancelling instead
/// waits for the maintainer: style `escape_cancels`). egui keeps a drag
/// while its widget is missing for a few frames; a drag that stopped
/// while the canvas wasn't drawn is cancelled as lost capture.
fn pointer_frame(ui: &Ui, response: &Response) -> PointerFrame {
    let button = [
        PointerButton::Primary,
        PointerButton::Secondary,
        PointerButton::Middle,
    ]
    .into_iter()
    .find(|b| response.drag_started_by(*b));
    // Read the response first: its methods lock the context, which
    // `ui.input` already holds inside its closure.
    let frame = PointerFrame {
        drag_started: button,
        dragging: response.dragged(),
        delta: response.drag_delta(),
        drag_stopped: response.drag_stopped(),
        clicked: response.clicked(),
        double_clicked: response.double_clicked(),
        secondary_clicked: response.secondary_clicked(),
        hovered: response.hovered(),
        focused: response.has_focus(),
        ..PointerFrame::default()
    };
    ui.input(|i| PointerFrame {
        pos: i.pointer.latest_pos(),
        press_origin: i.pointer.press_origin(),
        mods: i.modifiers,
        scroll_y: i.smooth_scroll_delta.y,
        pinch: i.zoom_delta(),
        delete: i.key_pressed(Key::Delete),
        backspace: i.key_pressed(Key::Backspace),
        escape: i.key_pressed(Key::Escape),
        ..frame
    })
}

/// What the gesture in progress draws on top, in screen terms.
fn overlay(geo: &ScreenGeometry, input: &CanvasInput, preview: &Preview, hover: &Hits) -> Overlay {
    match preview {
        Preview::Wire { from, at } => {
            let Some(start) = geo.port_pos(from) else {
                return Overlay::None;
            };
            let refused = hover
                .port
                .as_ref()
                .is_some_and(|to| to != from && !(input.accepts)(from, to));
            Overlay::Wire {
                from: start,
                side: from.side,
                to: *at,
                refused,
            }
        }
        Preview::BoxZoom(r) => Overlay::BoxZoom(*r),
        Preview::Move { .. } | Preview::None => Overlay::None,
    }
}
