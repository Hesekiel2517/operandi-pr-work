//! Work Plane Settings, a pinnable popover (Jason, 2026-12-25;
//! `option_popovers.rs` opens, pins and closes it). The position and
//! rotation rows are in `viewport/work_plane_moves.rs`.
use crate::*;

impl Operandi {
    pub(crate) fn work_plane_popover_rows(&mut self, ui: &mut Ui) {
        self.work_plane_placement_rows(ui);
        self.work_plane_settings_rows(ui);
        crate::form::rows::section(ui, "Display", false, |ui| {
            self.work_plane_display_rows(ui);
        });
    }

    /// Fixed, Plane, Align to Selection and Reset.
    fn work_plane_placement_rows(&mut self, ui: &mut Ui) {
        use crate::form::rows;
        let mut plane = self.editor.scene.workplane.clone();
        rows::check(ui, "Fixed", &mut plane.fixed)
            .on_hover_text("Keep the work plane where it is instead of following the view");
        // UIC-113: a choice is a dropdown here; picking a plane fixes it.
        let mut axis = if plane.fixed {
            plane.plane
        } else {
            self.actual_plane()
        };
        let shown = axis;
        rows::choice_d(
            ui,
            "Plane",
            &mut axis,
            &shown,
            &[(0, "XZ"), (1, "YZ"), (2, "XY")],
            "The major plane the work plane lies in",
        );
        if axis != shown {
            plane.plane = axis;
            plane.fixed = true;
            plane.rotation = None;
        }
        // UIC-04/160: the tooltips use the editable shortcuts, and the
        // buttons run the same commands as those keys.
        let align = rows::button(ui, "Align to Selection")
            .on_hover_text(format!(
                "Align to Selection{}\nFits the selection or visible polygons",
                self.shortcut("Align Work Plane to Selection"),
            ))
            .clicked();
        let reset = rows::button(ui, "Reset / Automatic")
            .on_hover_text(format!(
                "Reset / Automatic{}\nRestores the view-following plane",
                self.shortcut("Reset Work Plane"),
            ))
            .clicked();
        if reset || (!plane.fixed && self.editor.scene.workplane.fixed) {
            self.execute("operandi.workPlane.reset");
        } else if align {
            self.execute(operandi_core::workplane_fit::ALIGN_TO_SELECTION);
        } else if plane != self.editor.scene.workplane {
            self.set_workplane(plane, "Work plane set");
        }
    }

    /// What draws. Work Plane Opacity is the popover's last row (Jason,
    /// 2026-12-25), the same setting as in Preferences > Display.
    fn work_plane_display_rows(&mut self, ui: &mut Ui) {
        use crate::form::{Unit, rows};
        rows::check(ui, "Ground Grid", &mut self.display.settings.drawing.grid)
            .on_hover_text("Draw the ground grid in this view");
        rows::check(ui, "Ground X/Z Axes", &mut self.ground_axes).on_hover_text(
            "World X and Z axes, fading toward the viewport edges. Independent of workplane opacity.",
        );
        rows::check(ui, "Work Plane Axes", &mut self.axes)
            .on_hover_text("Draw the work plane's own axes");
        rows::check(ui, "Actual Plane Badge", &mut self.plane_widget)
            .on_hover_text("Show which plane the work plane is on");
        let before = self.viewport_preferences;
        let v = &mut self.viewport_preferences;
        rows::check(ui, "Show Work Plane", &mut v.workplane_display)
            .on_hover_text("Draw the work plane's own grid, apart from the ground grid");
        rows::number_d(
            ui,
            "Work Plane Opacity",
            &mut v.workplane_opacity,
            crate::viewport_preferences::ViewportPreferences::default().workplane_opacity,
            Unit::Percent,
            0..=100,
            "How strongly the work plane grid draws. Ground grid and tool handles are unaffected.",
        );
        if self.viewport_preferences != before
            && let Err(error) = self
                .viewport_preferences
                .save(&self.environment.paths().viewport_display())
        {
            self.status =
                format!("Work plane display changed; could not save display preference: {error}");
        }
    }
}
