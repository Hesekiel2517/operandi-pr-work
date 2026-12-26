//! Work Plane Settings, a pinnable popover (Jason, 2026-12-25;
//! `option_popovers.rs` opens, pins and closes it). The reference's rows
//! come first, in its order and with its names (GS-20/21); Operandi's own
//! follow (GS-25). The Rotate, Offset and Edit rows are in
//! `viewport/work_plane_moves.rs`.
use crate::*;

impl Operandi {
    pub(crate) fn work_plane_popover_rows(&mut self, ui: &mut Ui) {
        self.work_plane_command_rows(ui);
        self.work_plane_settings_rows(ui);
        self.work_plane_tool_row(ui);
        self.align_to_screen_row(ui);
        crate::form::rows::check(ui, "Draw Axes", &mut self.axes)
            .on_hover_text("Draw the work plane's own axes");
        self.work_plane_bookmark_rows(ui);
        // GS-22: the same page as Preferences > Input > Grid and Work Plane.
        if crate::form::rows::button(ui, "Grid and Work Plane Settings")
            .on_hover_text("Open Preferences at Input > Grid and Work Plane")
            .clicked()
        {
            self.open_preferences_page(crate::preferences::Page::Grid);
        }
        crate::form::rows::section(ui, "Placement", false, |ui| {
            self.work_plane_placement_rows(ui);
        });
        crate::form::rows::section(ui, "Display", false, |ui| {
            self.work_plane_display_rows(ui);
        });
    }

    /// Reset and Align. UIC-04/160: the tooltips use the editable
    /// shortcuts, and the buttons run the same commands as those keys.
    fn work_plane_command_rows(&mut self, ui: &mut Ui) {
        for (label, tip, line) in [
            (
                "Reset Work Plane",
                "Back to the automatic plane, which follows the view",
                "operandi.workPlane.reset",
            ),
            (
                "Align Work Plane to Selection",
                "Fits the selection or visible polygons",
                operandi_core::workplane_fit::ALIGN_TO_SELECTION,
            ),
        ] {
            // The labels are also the Input Map's names for these keys.
            let tip = format!("{label}{}\n{tip}", self.shortcut(label));
            if crate::form::rows::button(ui, label)
                .on_hover_text(tip)
                .clicked()
            {
                self.execute(line);
            }
        }
    }

    /// GS-43: a tool, so its button stays lit while it's on.
    fn work_plane_tool_row(&mut self, ui: &mut Ui) {
        let on = self.work_plane_tool_on();
        if crate::form::rows::toggle_button(ui, "Work Plane Tool", on)
            .on_hover_text(
                "Place the work plane with handles in the view. Nothing changes until you untick Preview in Tool Properties",
            )
            .clicked()
        {
            self.execute("operandi.workPlane.tool");
        }
    }

    /// Fixed and Plane.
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
        if !plane.fixed && self.editor.scene.workplane.fixed {
            self.execute("operandi.workPlane.reset");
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
            "Draw the ground grid's X and Z axis lines. They hide with the ground grid.",
        );
        rows::check(ui, "Actual Plane Badge", &mut self.plane_widget)
            .on_hover_text("Show which plane the work plane is on");
        let before = self.viewport_preferences;
        let v = &mut self.viewport_preferences;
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
