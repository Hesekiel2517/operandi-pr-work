//! C opens Channel Haul's panel (Jason 2026-12-16): turning Channel Haul
//! on with its command (the C key over a 3D view, the menu) opens Mini
//! Properties centred at the bottom of the 3D view, showing each channel
//! the tool hauls with its name and value
//! (`channel_haul_ui::channel_haul_properties`); the values drag there
//! too. The panel goes when Channel Haul turns off (C again, Q, Esc,
//! another tool). A Mini Properties the Space key opened is left alone:
//! it was the user's, not the tool's (UIC-66). While the tool is on, the
//! status line reads "Channel Haul [Snap: ON/OFF]".
use crate::tools::mini_properties::{self, MiniProperties};
use crate::*;

/// The status line's text while Channel Haul is on starts with this.
const STATUS: &str = "Channel Haul [Snap: ";
/// Gap between the panel's bottom and the 3D view's bottom edge, points.
const BOTTOM_GAP: f32 = 12.;

impl Operandi {
    /// After the Channel Haul command: when the tool came on and Mini
    /// Properties isn't open, opens it as the tool's panel.
    pub(crate) fn open_channel_haul_panel(&mut self) {
        if self.editor.session.channel_haul.is_none() {
            return;
        }
        self.status = self.channel_haul_status();
        if self.mini_properties.is_some() {
            return;
        }
        // The pop-over hangs above-left of `at` (MP-04), so `at` is the
        // bottom-right corner of a panel centred on the view's bottom.
        let view = self.viewport_rect;
        let width = mini_properties::width(self);
        let at = pos2(
            view.center().x + width / 2. + mini_properties::OFFSET,
            view.bottom() - BOTTOM_GAP + mini_properties::OFFSET,
        );
        self.mini_properties = Some(MiniProperties {
            at,
            moved: Vec2::ZERO,
            top_left: None,
            by_haul: true,
        });
    }

    /// "Channel Haul [Snap: OFF]".
    fn channel_haul_status(&self) -> String {
        let snap = if self.snapping.enabled { "ON" } else { "OFF" };
        format!("{STATUS}{snap}]")
    }

    /// Once a frame: the panel C opened closes once Channel Haul is off,
    /// and the status line follows the tool (and Snap) while it is on.
    pub(crate) fn channel_haul_panel_frame(&mut self) {
        let on = self.editor.session.channel_haul.is_some();
        if self.mini_properties.is_some_and(|m| m.by_haul) && !on {
            self.mini_properties = None;
        }
        if self.status.starts_with(STATUS) {
            self.status = if on {
                self.channel_haul_status()
            } else {
                String::new()
            };
        }
    }
}
