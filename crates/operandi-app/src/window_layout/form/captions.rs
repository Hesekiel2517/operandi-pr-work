//! Rows whose name is small text under the field instead of a label column
//! beside it: number fields standing side by side, as in the value strip
//! (UIC-332). `with` turns every `rows::row` drawn inside it into one.
use super::layout::panel::ROW_HEIGHT;
use crate::theme;
use eframe::egui::{InnerResponse, TextWrapMode};
use eframe::egui::{Label, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2};
use std::cell::Cell;

/// The name's text size and the room it takes under the field, points.
const TEXT_SIZE: f32 = 10.5;
const TEXT_ROOM: f32 = 14.;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Draws the rows in `add` with their names under the fields.
pub(crate) fn with<R>(add: impl FnOnce() -> R) -> R {
    let before = ON.replace(true);
    let r = add();
    ON.set(before);
    r
}

/// Whether rows are drawn that way now.
pub(crate) fn on() -> bool {
    ON.get()
}

/// `rows::row`, the width of `ui` with `label` under the field.
pub(super) fn row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let size = vec2(ui.available_width(), ROW_HEIGHT + TEXT_ROOM);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let split = rect.top() + ROW_HEIGHT;
    let field = Rect::from_min_max(rect.min, pos2(rect.right(), split));
    let mut child = ui.new_child(UiBuilder::new().max_rect(field));
    let inner = add(&mut child);
    let text = RichText::new(label)
        .size(TEXT_SIZE)
        .color(theme::text().gamma_multiply(0.8));
    ui.put(
        Rect::from_min_max(pos2(rect.left(), split), rect.max),
        Label::new(text)
            .wrap_mode(TextWrapMode::Truncate)
            .selectable(false),
    );
    InnerResponse::new(inner, response)
}
