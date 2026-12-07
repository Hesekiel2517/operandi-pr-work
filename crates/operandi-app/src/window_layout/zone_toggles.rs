//! The zone toggles at the top bar's right end (#809): one button each for
//! the Left, Lower and Right Viewport (window_pie.rs), always there while
//! the bar shows, also with every zone hidden, so a zone comes back with
//! one click.
//!
//! A click runs the zone's own line (`operandi.layout.zone zone:<word>`,
//! UIC-220), so the buttons, the Windows pie and scripts share one path.
//! A button is lit in the accent colour while its zone is open (UIC-23,
//! a toggle: UIC-24) and its tooltip names the zone and its key (UIC-04),
//! an Input Map row's or one added with Map Command to Key or
//! `operandi.key.bind`. In What's This? (F1) a click opens the zones'
//! guide page by the zone command's help id (UIC-06, UIC-302).
//!
//! The top bar keeps their room at its right end before it lays out its
//! other controls (`top_bar_row`), so they stay on screen at the smallest
//! window width.
//!
//! The glyphs are drawn here: a window outline with the zone's side filled
//! in. Placeholder icons until the icon studio has rendered ones.
use crate::window_pie::{ZONE, Zone};
use crate::*;

/// The order the buttons sit in, left to right: as the zones lie around
/// the views.
pub(crate) const ORDER: [Zone; 3] = [Zone::Left, Zone::Lower, Zone::Right];
/// A button's size, as the zone strips' buttons (window_pie.rs).
const BUTTON: f32 = 20.;
/// The glyph's window outline inside a button.
const GLYPH: Vec2 = vec2(14., 11.);
/// How much of the glyph's window the zone's side takes.
const SIDE_SHARE: f32 = 0.34;

/// The room the toggles take at the end of a row: the buttons, the
/// spacing between them, and one more as a gap before them.
pub(crate) fn width(ui: &Ui) -> f32 {
    let count = ORDER.len() as f32;
    count * BUTTON + count * ui.spacing().item_spacing.x
}

/// Whether two command lines are the same line, spacing and letter case
/// aside.
fn same_line(a: &str, b: &str) -> bool {
    a.split_whitespace()
        .map(str::to_ascii_lowercase)
        .eq(b.split_whitespace().map(str::to_ascii_lowercase))
}

impl Operandi {
    /// The key that runs `line`, as a button shows it ("  [K] "): its
    /// Input Map row, else a key added for the line (Map Command to Key,
    /// `operandi.key.bind`), else nothing.
    pub(crate) fn zone_key(&self, line: &str) -> String {
        let row = self.shortcut(line);
        if !row.is_empty() {
            return row;
        }
        self.global_keys
            .extras
            .iter()
            .find(|key| !key.chord.is_empty() && same_line(&key.command, line))
            .map(|key| format!("  [{}] ", input::display_chord(&key.chord)))
            .unwrap_or_default()
    }

    /// The three toggles, drawn right to left so they end at the bar's
    /// right edge; `ui` is a right-to-left layout.
    pub(crate) fn zone_toggles(&mut self, ui: &mut Ui) {
        for zone in ORDER.into_iter().rev() {
            self.zone_toggle(ui, zone);
        }
    }

    fn zone_toggle(&mut self, ui: &mut Ui, zone: Zone) {
        let line = zone.line();
        let open = self.line_state(&line).is_some_and(|state| state.on);
        let (rect, response) = ui.allocate_exact_size(vec2(BUTTON, BUTTON), Sense::click());
        #[cfg(test)]
        self.window_pie.toggles.insert(zone, rect);
        self.help_region(rect, ZONE);
        if open {
            ui.painter()
                .rect_filled(rect, 3., ui.visuals().selection.bg_fill);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 3., theme::hover());
        }
        paint_glyph(ui, rect, zone, open);
        let tip = format!(
            "{}{}\nShows or hides it",
            zone.title(),
            self.zone_key(&line)
        );
        if response.on_hover_text(tip).clicked() {
            self.execute(&line);
        }
    }
}

/// A window outline with `zone`'s side filled.
fn paint_glyph(ui: &Ui, button: Rect, zone: Zone, open: bool) {
    let colour = if open {
        ui.visuals().selection.stroke.color
    } else {
        theme::text()
    };
    let frame = Rect::from_center_size(button.center(), GLYPH);
    let side = match zone {
        Zone::Left => {
            Rect::from_min_size(frame.min, vec2(frame.width() * SIDE_SHARE, frame.height()))
        }
        Zone::Right => Rect::from_min_max(
            pos2(frame.right() - frame.width() * SIDE_SHARE, frame.top()),
            frame.max,
        ),
        Zone::Lower => Rect::from_min_max(
            pos2(frame.left(), frame.bottom() - frame.height() * SIDE_SHARE),
            frame.max,
        ),
    };
    let painter = ui.painter();
    painter.rect_filled(side, 0., colour);
    painter.rect_stroke(
        frame,
        1.,
        Stroke::new(1_f32, colour),
        egui::StrokeKind::Inside,
    );
}
