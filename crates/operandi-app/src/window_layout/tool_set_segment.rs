//! The tool set buttons (Model, UV, Brush, …) at the mode bar's left end
//! (Jason, 2026-12-17, "centred modes" mock-up). The row that held them
//! under the menu bar, with the logo, is gone, so the views gain its
//! height.
//!
//! The buttons sit in a segment as wide as the docked toolbox column, so
//! they stand right above the toolbox and the selection modes after them
//! start at the 3D view's left edge. A column too narrow for every label
//! first tightens the buttons' padding, then moves the sets that still
//! don't fit into a "▾" menu at the segment's end, like the tab row's
//! overflow (UIC-155). With no toolbox column under the bar (the toolbox
//! floats, its column is collapsed, or the bar sits beside the message
//! line at the bottom) the buttons take their natural width.
//!
//! A click runs `operandi.toolbox.set <set>`, as the old row's buttons
//! did: it only swaps the toolbox tabs, never the layout.
use crate::window_layout::toolbox::ToolSet;
use crate::*;

/// The horizontal button padding when the column is too narrow for the
/// normal padding: enough to keep the selected button's fill around its
/// label.
const TIGHT_PADDING: f32 = 3.;
/// The overflow button's glyph (as the tab row's, UIC-155).
const OVERFLOW_GLYPH: &str = "▾";
/// How far the toolbox column's left edge may sit from the bar's left
/// edge and still count as the column under the bar (panel margins).
const COLUMN_SLACK: f32 = 16.;

/// How many of the buttons, in order, fit in `room` when their labels are
/// `labels` wide, each with `padding` on both sides and `spacing` between
/// them, keeping `overflow` (plus one `spacing`) for the "▾" button when
/// they don't all fit.
pub(crate) fn sets_that_fit(
    labels: &[f32],
    padding: f32,
    spacing: f32,
    overflow: f32,
    room: f32,
) -> usize {
    let width = |count: usize| {
        labels[..count]
            .iter()
            .map(|w| w + 2. * padding)
            .sum::<f32>()
            + spacing * count.saturating_sub(1) as f32
    };
    if width(labels.len()) <= room {
        return labels.len();
    }
    (0..labels.len())
        .rev()
        .find(|&count| width(count) + spacing + overflow <= room)
        .unwrap_or(0)
}

impl Operandi {
    /// The tool set segment at the start of the mode bar's row.
    pub(crate) fn tool_set_segment(&mut self, ui: &mut Ui) {
        #[cfg(test)]
        self.layouts.tool_set_rects.clear();
        let start = ui.cursor().min.x;
        let spacing = ui.spacing().item_spacing.x;
        // The segment ends one item gap before the column's right edge, so
        // the next part (the selection modes) starts on that edge.
        let room = self
            .toolbox_column_right(ui)
            .map(|right| right - start - spacing)
            .filter(|&room| room > 0.);
        let labels: Vec<f32> = ToolSet::ALL
            .iter()
            .map(|set| label_width(ui, set.label()))
            .collect();
        let normal = ui.spacing().button_padding.x;
        let overflow = label_width(ui, OVERFLOW_GLYPH) + 2. * TIGHT_PADDING;
        let (padding, shown) = match room {
            None => (normal, labels.len()),
            Some(room) if sets_that_fit(&labels, normal, spacing, 0., room) == labels.len() => {
                (normal, labels.len())
            }
            Some(room) => (
                TIGHT_PADDING,
                sets_that_fit(&labels, TIGHT_PADDING, spacing, overflow, room),
            ),
        };
        ui.scope(|ui| {
            ui.spacing_mut().button_padding.x = padding;
            for &set in &ToolSet::ALL[..shown] {
                self.tool_set_button(ui, set);
            }
            if shown < ToolSet::ALL.len() {
                self.tool_set_overflow(ui, &ToolSet::ALL[shown..]);
            }
        });
        match room {
            Some(room) => {
                let used = ui.cursor().min.x - start - spacing;
                ui.add_space((room - used).max(0.));
            }
            None => {
                ui.separator();
            }
        }
        #[cfg(test)]
        {
            self.layouts.tool_set_segment_rect = Some(Rect::from_x_y_ranges(
                start..=ui.cursor().min.x,
                ui.max_rect().y_range(),
            ));
        }
    }

    fn tool_set_button(&mut self, ui: &mut Ui, set: ToolSet) {
        let line = format!("operandi.toolbox.set {}", set.label());
        let on = self
            .commands
            .state(self, &line)
            .is_some_and(|state| state.on);
        let response = ui.add(Button::selectable(on, set.label()));
        #[cfg(test)]
        self.layouts.tool_set_rects.push((set, response.rect));
        if response.clicked() {
            self.execute(&line);
        }
    }

    /// The "▾" button with the sets that didn't fit, one per line (UIC-155).
    fn tool_set_overflow(&mut self, ui: &mut Ui, hidden: &[ToolSet]) {
        let names: Vec<&str> = hidden.iter().map(|set| set.label()).collect();
        let response = ui
            .button(OVERFLOW_GLYPH)
            .on_hover_text(format!("More tool sets: {}", names.join(", ")));
        #[cfg(test)]
        {
            self.layouts.tool_set_overflow_rect = Some(response.rect);
        }
        egui::Popup::menu(&response).show(|ui| {
            for &set in hidden {
                self.tool_set_button(ui, set);
            }
        });
    }

    /// The screen x of the docked toolbox column's right edge (the 3D
    /// view's left edge), when that column starts at the bar's left end.
    fn toolbox_column_right(&self, ui: &Ui) -> Option<f32> {
        if self.is_floating(floating::Panel::Toolbox) || self.layouts.left_collapsed {
            return None;
        }
        let laid_out = if self.layouts.mixed_dock {
            let tree = &self.views.main;
            let id = crate::toolbar_mode::bar_column(tree)
                .map(|bar| bar.split)
                .or_else(|| tree.tiles.find_pane(&operandi_layout::Pane::Toolbox))?;
            tree.tiles.rect(id)
        } else {
            egui::containers::panel::PanelState::load(ui.ctx(), Id::new("tools")).map(|s| s.rect)
        };
        // The views are laid out after this bar, so on a layout's first
        // frame the column has no rect yet: assume the shipped width at
        // the window's left edge, so the bar doesn't jump a frame later.
        let column = laid_out.unwrap_or_else(|| {
            let window = ui.ctx().content_rect();
            Rect::from_x_y_ranges(
                window.left()..=window.left() + crate::window_layout::layout::LEFT_DEFAULT,
                window.y_range(),
            )
        });
        (column.left() <= ui.max_rect().left() + COLUMN_SLACK).then_some(column.right())
    }
}

/// A button label's text width.
fn label_width(ui: &Ui, label: &str) -> f32 {
    egui::WidgetText::from(label)
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Button,
        )
        .size()
        .x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_set_fits_a_wide_column() {
        // 3 × (40 + 8) + 2 × 4 = 152.
        assert_eq!(sets_that_fit(&[40.; 3], 4., 4., 20., 152.), 3);
    }

    #[test]
    fn a_narrow_column_keeps_room_for_the_overflow_button() {
        // Two sets: 96 + 4 + 20 = 120 fits under 151; three need 152.
        assert_eq!(sets_that_fit(&[40.; 3], 4., 4., 20., 151.), 2);
        // One set: 48 + 4 + 20 = 72.
        assert_eq!(sets_that_fit(&[40.; 3], 4., 4., 20., 100.), 1);
        assert_eq!(sets_that_fit(&[40.; 3], 4., 4., 20., 10.), 0);
    }
}
