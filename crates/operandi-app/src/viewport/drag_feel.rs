//! Drag feel for a tool's plain drag off the handles (Jason, 2026-12-14,
//! approved departure DF-01/DF-02 in docs/SPECIFICATION_QUESTIONS.md):
//!
//! - DF-01 **Up/down boost**: moving the mouse forward and back is harder
//!   than left and right, so up/down travel counts `vertical_gain` times.
//! - DF-02 **Slip tolerance**: a drag off the handles drives both of a
//!   tool's values at once (DT-Q19). The first clear direction is the
//!   drag's main one; the other direction is ignored while the pointer
//!   stays inside a cone of `slip_deg` around the main direction (at least
//!   `slip_px` near the press), and counts from the cone's edge after
//!   that (no jump). The cone grows with the drag, so the drift of a long
//!   sweep doesn't add Inset or Mitering by accident (Jason 2026-12-14: a
//!   fixed 60 px still let long sideways drags miter at the end).
//!
//! Both are Preferences > Display > Tool Handles settings
//! (`HandlePreferences::vertical_drag_gain`, `drag_slip_px`). TEMPORARY
//! (DF-03): a small "Drag Feel (tuning)" window shows the same two values
//! while a tool that uses them is on, so Jason can dial in the defaults;
//! delete `drag_feel_window` and its one call once he has.
use crate::handle_preferences::HandlePreferences;
use eframe::egui::{self, Context, Vec2};
use glam::DVec3;
use operandi_core::Tool;

/// Tools whose up/down drag off the handles drives a value (DF-01). Tools
/// whose drag follows the pointer in the view (Edge Extend, Vertex Tear)
/// keep 1:1.
pub(crate) fn boosts_vertical(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Bevel
            | Tool::EdgeBevel
            | Tool::EdgeExtrude
            | Tool::VertexExtrude
            | Tool::Shift
            | Tool::TwistBevel
            | Tool::Push
    )
}

/// Tools whose drag off the handles drives two values at once, one per
/// direction (DT-Q19), and so get the slip tolerance (DF-02).
pub(crate) fn has_slip_tolerance(tool: Tool) -> bool {
    matches!(
        tool,
        Tool::Bevel | Tool::EdgeBevel | Tool::EdgeExtrude | Tool::VertexExtrude
    )
}

/// `d` (screen travel from the press, y down) shaped for `tool` (DF-01,
/// DF-02) with up/down counting `gain` times and a slip tolerance of
/// `slip` px or `slip_deg` degrees off the main direction, whichever is
/// larger.
/// `main` is the press's main direction, `DVec3::X` sideways or
/// `DVec3::Y` up/down: picked once the pointer has left the
/// `AXIS_LOCK_PX` click zone and kept until the next press.
pub(crate) fn shape_with(
    tool: Tool,
    d: Vec2,
    main: &mut Option<DVec3>,
    gain: f32,
    slip: f32,
    slip_deg: f32,
) -> Vec2 {
    let mut d = d;
    if has_slip_tolerance(tool) {
        if main.is_none() && d.x.abs().max(d.y.abs()) >= operandi_core::haul::feel::AXIS_LOCK_PX {
            *main = Some(if d.x.abs() >= d.y.abs() {
                DVec3::X
            } else {
                DVec3::Y
            });
        }
        let cone = slip_deg.clamp(0., 89.).to_radians().tan();
        let ease = |minor: f32, major: f32| {
            let allowance = slip.max(major.abs() * cone);
            minor.signum() * (minor.abs() - allowance).max(0.)
        };
        match *main {
            Some(m) if m == DVec3::X => d.y = ease(d.y, d.x),
            Some(_) => d.x = ease(d.x, d.y),
            // Still inside the click zone: nothing is decided, and the
            // tool hasn't started changing anything visible yet.
            None => {}
        }
    }
    if boosts_vertical(tool) {
        d.y *= gain;
    }
    d
}

impl crate::Operandi {
    /// The press's drag off the handles, shaped by the user's drag feel
    /// (DF-01, DF-02). Reuses the per-press `haul_axis` for the main
    /// direction: off-handle drags never take a Ctrl axis lock.
    pub(super) fn shaped_off_handle_travel(&mut self, tool: Tool, d: Vec2) -> Vec2 {
        let h = &self.handle_preferences;
        let (gain, slip, deg) = (h.vertical_drag_gain, h.drag_slip_px, h.drag_slip_deg);
        shape_with(tool, d, &mut self.haul_axis, gain, slip, deg)
    }

    /// TEMPORARY tuning window (DF-03, Jason 2026-12-14; tuning only, a
    /// sanctioned exception to the bible's panel rules): the two drag-feel
    /// preferences as sliders, shown while a tool that uses either is on.
    pub(crate) fn drag_feel_window(&mut self, ctx: &Context) {
        // Test apps drive the viewport by pointer; a window over it would
        // take their drags.
        if cfg!(test) {
            return;
        }
        let Some(tool) = self.editor.session.live.as_ref().map(|l| l.tool) else {
            return;
        };
        if !boosts_vertical(tool) && !has_slip_tolerance(tool) {
            return;
        }
        let before = self.handle_preferences;
        let h = &mut self.handle_preferences;
        // Bottom right, out of the way of the model; it can be moved.
        let corner = ctx.content_rect().right_bottom() - egui::vec2(24., 48.);
        egui::Window::new("Drag Feel (tuning)")
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .default_pos(corner)
            .resizable(false)
            .default_width(260.)
            .show(ctx, |ui| drag_feel_sliders(ui, h));
        if self.handle_preferences != before {
            self.save_handle_preferences();
        }
    }
}

/// The tuning window's body.
fn drag_feel_sliders(ui: &mut egui::Ui, h: &mut HandlePreferences) {
    use crate::handle_preferences::{DRAG_SLIP_DEG_RANGE, DRAG_SLIP_RANGE, VERTICAL_GAIN_RANGE};
    ui.add(egui::Slider::new(&mut h.vertical_drag_gain, VERTICAL_GAIN_RANGE).text("Up/down boost"))
        .on_hover_text("Forward/back mouse travel counts this many times");
    ui.add(egui::Slider::new(&mut h.drag_slip_px, DRAG_SLIP_RANGE).text("Slip tolerance (px)"))
        .on_hover_text("After a drag starts one way, the other direction ignores this many pixels");
    ui.add(egui::Slider::new(&mut h.drag_slip_deg, DRAG_SLIP_DEG_RANGE).text("Slip angle (°)"))
        .on_hover_text("The other direction is ignored while the drag stays within this angle of the main one; grows with long drags");
    if ui.button("Reset").clicked() {
        let d = HandlePreferences::default();
        h.vertical_drag_gain = d.vertical_drag_gain;
        h.drag_slip_px = d.drag_slip_px;
        h.drag_slip_deg = d.drag_slip_deg;
    }
    ui.weak(
        "Temporary: tell Claude the numbers that feel right. Also in Preferences > Tool Handles.",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    #[test]
    fn sideways_start_ignores_a_small_vertical_wobble() {
        let mut main = None;
        let d = shape_with(Tool::Bevel, vec2(40., -8.), &mut main, 1.5, 12., 0.);
        assert_eq!(main, Some(DVec3::X));
        assert_eq!(d, vec2(40., 0.));
    }

    #[test]
    fn the_minor_direction_counts_past_the_tolerance_without_a_jump() {
        let mut main = Some(DVec3::X);
        let d = shape_with(Tool::Bevel, vec2(40., -20.), &mut main, 1., 12., 0.);
        assert_eq!(d, vec2(40., -8.));
        let d = shape_with(Tool::Bevel, vec2(40., -12.), &mut main, 1., 12., 0.);
        assert_eq!(d, vec2(40., 0.));
    }

    #[test]
    fn vertical_start_boosts_up_and_eases_sideways() {
        let mut main = None;
        let d = shape_with(Tool::EdgeBevel, vec2(5., -30.), &mut main, 1.5, 12., 0.);
        assert_eq!(main, Some(DVec3::Y));
        assert_eq!(d, vec2(0., -45.));
        // The main direction stays even when sideways later wins.
        let d = shape_with(Tool::EdgeBevel, vec2(50., -30.), &mut main, 1.5, 12., 0.);
        assert_eq!(d, vec2(38., -45.));
    }

    #[test]
    fn single_value_tools_boost_without_tolerance() {
        let mut main = None;
        let d = shape_with(Tool::Push, vec2(6., -10.), &mut main, 1.5, 12., 0.);
        assert_eq!(main, None);
        assert_eq!(d, vec2(6., -15.));
    }

    #[test]
    fn pointer_following_tools_are_untouched() {
        let mut main = None;
        let d = shape_with(Tool::EdgeExtend, vec2(6., -10.), &mut main, 1.5, 12., 0.);
        assert_eq!(d, vec2(6., -10.));
    }

    #[test]
    fn inside_the_click_zone_nothing_is_decided() {
        let mut main = None;
        let d = shape_with(Tool::Bevel, vec2(2., -3.), &mut main, 1., 12., 0.);
        assert_eq!(main, None);
        assert_eq!(d, vec2(2., -3.));
    }

    #[test]
    fn the_cone_ignores_the_drift_of_a_long_sweep() {
        // 400 px sideways with 100 px of drift: inside a 20° cone
        // (tan 20° x 400 = 146 px), so no miter, however far the 12 px
        // allowance was passed.
        let mut main = None;
        let d = shape_with(Tool::EdgeBevel, vec2(400., -100.), &mut main, 1., 12., 20.);
        assert_eq!(d, vec2(400., 0.));
    }

    #[test]
    fn a_diagonal_past_the_cone_counts_from_its_edge() {
        let mut main = Some(DVec3::X);
        let d = shape_with(Tool::Bevel, vec2(100., -100.), &mut main, 1., 12., 20.);
        let edge = 100. * 20f32.to_radians().tan();
        assert!((d.y + (100. - edge)).abs() < 1e-3, "{d:?}");
    }
}
