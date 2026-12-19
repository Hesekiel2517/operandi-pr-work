//! The vertical rhythm of an Open toolbox form (taller toolbox rows,
//! 2026-12-18; measured spec TBH-05..07): the gaps between rows, the
//! groups they make, the dividers between groups and the section headers.
//!
//! In Open the form's own item spacing is zero and [`Groups`] places
//! every gap, so the numbers below are exact. Sizes are points at 1×;
//! Interface Scale applies on top, like every other size.
use crate::form::command_form::Item;
use crate::*;

/// TBH-05: rows in a group are 2 pt apart.
pub(crate) const ROW_GAP: f32 = 2.;
/// TBH-05: a group is 2 pt taller than its rows and gaps: 1 pt above its
/// first row and 1 pt below its last (built as padding, not as taller
/// first and last rows, so every row in a group is the same height).
pub(crate) const GROUP_EDGE: f32 = 1.;
/// TBH-06: between two groups, 6 pt, a 1 pt divider line, then 5 pt,
/// measured from the groups' edges.
pub(crate) const DIVIDER_ABOVE: f32 = 6.;
pub(crate) const DIVIDER_LINE: f32 = 1.;
pub(crate) const DIVIDER_BELOW: f32 = 5.;
/// TBH-06: the divider line is set in from the rows' left and right.
pub(crate) const DIVIDER_INSET: f32 = 3.;
/// TBH-07: a section header (Tools, Commands) is 16 pt tall, with 4 pt
/// above and below.
pub(crate) const HEADER_HEIGHT: f32 = 16.;
pub(crate) const HEADER_GAP: f32 = 4.;
/// The section whose rows are command rows (TBH-04): a heading or
/// divider with this label.
pub(crate) const COMMANDS_LABEL: &str = "Commands";

/// Where an Open form is in its groups as it draws.
#[derive(Default)]
pub(crate) struct Groups {
    /// A group's first row has been drawn and its bottom edge hasn't.
    in_group: bool,
    /// The items being drawn are in the Commands section (TBH-04).
    pub(crate) commands: bool,
}

impl Groups {
    /// The gap before `item`: a row's gap or a group's top edge, or the
    /// bottom edge of the group a divider or header ends. A section
    /// header also says whether the Commands section starts.
    pub(crate) fn before(&mut self, ui: &mut Ui, item: &Item) {
        match item {
            Item::Button(..)
            | Item::Row(..)
            | Item::Hold { .. }
            | Item::Flyout { .. }
            | Item::Menu { .. }
            | Item::Widget(_)
            | Item::Missing(_) => {
                ui.add_space(if self.in_group { ROW_GAP } else { GROUP_EDGE });
                self.in_group = true;
            }
            Item::Section { label, .. } | Item::Heading { label, .. } => {
                self.end(ui);
                self.commands = label == COMMANDS_LABEL;
            }
            Item::Separator => self.end(ui),
            Item::SectionEnd | Item::Space(_) | Item::Property(_) => {}
        }
    }

    /// Closes the open group with its bottom edge.
    pub(crate) fn end(&mut self, ui: &mut Ui) {
        if self.in_group {
            ui.add_space(GROUP_EDGE);
            self.in_group = false;
        }
    }
}

/// A divider between groups (TBH-06): its whole height, with the line
/// drawn `DIVIDER_ABOVE` down from the top. The rect is returned.
pub(crate) fn divider(ui: &mut Ui) -> Rect {
    let height = DIVIDER_ABOVE + DIVIDER_LINE + DIVIDER_BELOW;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let line = Rect::from_min_size(
        pos2(rect.left() + DIVIDER_INSET, rect.top() + DIVIDER_ABOVE),
        vec2((rect.width() - 2. * DIVIDER_INSET).max(0.), DIVIDER_LINE),
    );
    // The colour ui.separator() drew with before.
    let colour = ui.visuals().widgets.noninteractive.bg_stroke.color;
    ui.painter().rect_filled(line, 0., colour);
    rect
}

/// A section header (TBH-07): 4 pt, the [`HEADER_HEIGHT`] header `draw`
/// allocates, 4 pt. Returns what `draw` returns.
pub(crate) fn header<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(HEADER_GAP);
    let drawn = draw(ui);
    ui.add_space(HEADER_GAP);
    drawn
}

/// A plain heading's row (TBH-07): `text` at the left, centred in a
/// [`HEADER_HEIGHT`] row and cut with "…" when the bar is narrow
/// (Sylvain, 2026-12-02). Returns the row.
pub(crate) fn heading(ui: &mut Ui, text: RichText) -> Rect {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), Sense::hover());
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.add(egui::Label::new(text).truncate());
    rect
}
