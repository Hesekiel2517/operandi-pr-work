//! The search field over a panel's rows (UIC-335): a magnifying glass with a
//! text box beside it, in Properties and in Preferences. Where a panel is
//! too narrow for the box, only the glass shows and a click opens the box
//! over the whole line. `form::find_rows` finds the rows.
use crate::*;

/// The line's height, points.
pub(crate) const HEIGHT: f32 = 20.;
/// The magnifying glass's room.
pub(crate) const GLASS: f32 = 20.;
/// The narrowest useful text box, and the widest one beside other buttons.
const MIN_BOX: f32 = 60.;
const MAX_BOX: f32 = 220.;
/// Room for the clear button inside the box (UIC-324).
const CLEAR: f32 = 18.;

/// What is typed, and whether a narrow panel's box is open. Not saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Search {
    pub(crate) text: String,
    open: bool,
    /// The box takes the keyboard when it is next drawn.
    focus: bool,
}

/// How the field fits its line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    /// The glass and the box, this wide together, beside the line's buttons.
    Beside(f32),
    /// Only the glass.
    Glass,
    /// The glass and the box over the whole line, buttons and all.
    WholeLine,
}

impl Search {
    pub(crate) fn active(&self) -> bool {
        crate::form::find_rows::active(&self.text)
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// Opens the box with the keyboard in it.
    pub(crate) fn start(&mut self) {
        self.open = true;
        self.focus = true;
    }

    /// Where the field goes with `room` left beside the line's buttons.
    pub(crate) fn place(&self, room: f32) -> Place {
        if room >= GLASS + MIN_BOX {
            Place::Beside(room.min(GLASS + MAX_BOX))
        } else if self.open || !self.text.is_empty() {
            // What hides rows always shows.
            Place::WholeLine
        } else {
            Place::Glass
        }
    }

    /// Draws the field in `rect`; returns the text box's id while it shows
    /// (the app's shortcuts leave a text box's keys alone). Esc in it
    /// clears it.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        id: &str,
        rect: Rect,
        place: Place,
        tip: &str,
    ) -> Option<Id> {
        let glass = Rect::from_min_size(rect.min, vec2(GLASS, rect.height()));
        let id = ui.id().with(id);
        #[cfg(test)]
        crate::ui_inventory::row_rect("search glass", glass);
        let button = ui
            .interact(glass, id.with("glass"), Sense::click())
            .on_hover_text(tip);
        button.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Search"));
        paint_glass(ui, glass, button.hovered());
        if button.clicked() {
            self.start();
            ui.ctx().request_repaint();
        }
        if place == Place::Glass {
            return None;
        }
        let field = Rect::from_min_max(pos2(glass.right(), rect.top()), rect.max);
        Some(self.text_box(ui, id.with("text"), field, tip))
    }

    fn text_box(&mut self, ui: &mut Ui, id: Id, rect: Rect, tip: &str) -> Id {
        #[cfg(test)]
        crate::ui_inventory::row_rect("search box", rect);
        let mut margin = egui::Margin::symmetric(4, 2);
        margin.right += CLEAR as i8;
        let field = ui.place(
            rect,
            crate::controls::field_edit::singleline(&mut self.text)
                .id(id)
                .margin(margin)
                .vertical_align(Align::Center)
                .min_size(rect.size())
                .desired_width(rect.width()),
        );
        let field = field.on_hover_text(tip);
        crate::numeric_tab::register(ui, &field, Some(self.text.as_str()));
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        if field.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                self.clear();
            }
            // An empty box in a narrow panel goes back to the glass.
            self.open &= !self.text.is_empty();
        }
        if !self.text.is_empty() {
            let mut at = rect;
            at.min.x = at.max.x - CLEAR;
            #[cfg(test)]
            crate::ui_inventory::row_rect("search clear", at);
            let clear = ui
                .place(at, Button::new("×").small().frame_when_inactive(false))
                .on_hover_text("Clear Search");
            if clear.clicked() {
                self.text.clear();
                field.request_focus();
                ui.ctx().request_repaint();
            }
        }
        id
    }
}

/// The glass: a ring and its handle, drawn like the viewport header's Zoom.
fn paint_glass(ui: &Ui, rect: Rect, hovered: bool) {
    let color = if hovered {
        theme::text()
    } else {
        theme::weak_text()
    };
    let stroke = Stroke::new(1.5_f32, color);
    let lens = rect.center() + vec2(-1.5, -1.5);
    ui.painter().circle_stroke(lens, 4., stroke);
    ui.painter()
        .line_segment([lens + vec2(2.9, 2.9), lens + vec2(6.5, 6.5)], stroke);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_line_shows_the_glass_until_it_is_opened() {
        let mut search = Search::default();
        assert_eq!(search.place(400.), Place::Beside(GLASS + MAX_BOX));
        assert_eq!(search.place(120.), Place::Beside(120.));
        assert_eq!(search.place(79.), Place::Glass);
        search.open = true;
        assert_eq!(search.place(79.), Place::WholeLine);
        // Text typed in a wide panel stays in sight in a narrow one.
        search.open = false;
        search.text = "blur".into();
        assert_eq!(search.place(79.), Place::WholeLine);
    }
}
