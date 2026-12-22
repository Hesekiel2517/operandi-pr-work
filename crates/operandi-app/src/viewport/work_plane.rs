//! The plane and centre a newly placed point lands on: the work plane, moved
//! by Locked Plane Offset, and the depth a view without perspective keeps.
use super::*;

/// The action that shows or hides the work plane's grid (keypad *).
pub(crate) const WORK_PLANE_ACTION: &str = "Toggle Work Plane Display";

impl Operandi {
    /// `operandi.workPlane.alignToSelection` (WP-11, WP-20..28; issue
    /// #142): fix the work plane onto the selection, turned to face it
    /// (`workplane_fit`). With nothing selected it still fixes a plane
    /// (WP-13, WP-27).
    pub(crate) fn align_workplane_to_selection(&mut self) {
        let view_plane = self.units_preferences.view_plane(self.camera.basis().3);
        let plane = operandi_core::workplane_fit::fit_workplane(&self.editor.scene, view_plane);
        self.set_workplane(plane, "Work plane aligned to the selection");
    }
    /// `operandi.workPlane.reset` (WP-40): back to the automatic plane
    /// through the origin, as Work Plane Settings > Reset / Automatic.
    pub(crate) fn reset_workplane(&mut self) {
        self.set_workplane(
            operandi_core::Workplane::default(),
            "Work plane back to automatic",
        );
    }
    /// The top bar's Work Plane button (WP-10..12): grey (automatic) aligns
    /// the plane to the selection, lit (fixed) resets it. Either way the
    /// work plane is shown (Jason, 2026-12-06: "if someone clicks the
    /// button it should unhide it").
    pub(crate) fn toggle_workplane(&mut self) {
        if self.editor.scene.workplane.fixed {
            self.execute("operandi.workPlane.reset");
        } else {
            self.execute(operandi_core::workplane_fit::ALIGN_TO_SELECTION);
        }
    }
    /// Toggle Work Plane Display (SC-073): shows the work plane's grid, or
    /// hides it when this view draws it. The plane itself stays where it is.
    pub(crate) fn toggle_workplane_display(&mut self) {
        let plane = &self.editor.scene.workplane;
        let moved = plane.fixed || plane.center != DVec3::ZERO;
        let shown = self.viewport_preferences.workplane_display
            && self.display.settings.drawing.work_plane_grid(moved);
        if !shown {
            self.show_workplane();
            return;
        }
        self.viewport_preferences.workplane_display = false;
        if let Err(error) = self
            .viewport_preferences
            .save(&self.environment.paths().viewport_display())
        {
            self.status = format!("Work plane hidden; could not save display preference: {error}");
        }
    }
    /// Turn on the work plane's grid: Show Work Plane in the display
    /// preferences and in the current view.
    pub(crate) fn show_workplane(&mut self) {
        let plane = &self.editor.scene.workplane;
        let drawing = &mut self.display.settings.drawing;
        if !drawing.work_plane_grid(plane.fixed || plane.center != DVec3::ZERO) {
            drawing.work_plane = crate::view::view_display::WorkPlaneShow::Always;
        }
        if self.viewport_preferences.workplane_display {
            return;
        }
        self.viewport_preferences.workplane_display = true;
        if let Err(error) = self
            .viewport_preferences
            .save(&self.environment.paths().viewport_display())
        {
            self.status = format!("Work plane shown; could not save display preference: {error}");
        }
    }
    pub(crate) fn actual_plane(&self) -> u8 {
        if self.editor.scene.workplane.fixed {
            return self.editor.scene.workplane.plane;
        }
        self.units_preferences.view_plane(self.camera.basis().3)
    }
    /// The work plane's centre: the scene's, moved along the plane's normal
    /// by Locked Plane Offset while Lock Preferred Plane holds it.
    pub(crate) fn workplane_center(&self) -> DVec3 {
        let w = &self.editor.scene.workplane;
        let u = &self.units_preferences;
        if w.fixed || !u.lock_preferred {
            return w.center;
        }
        let normal = match u.preferred_plane {
            1 => DVec3::X,
            2 => DVec3::Z,
            _ => DVec3::Y,
        };
        w.center + normal * u.locked_offset
    }
    /// Where the plane for a newly placed point passes when it extends
    /// `from` (the current point of a sketch or curve). In a view without
    /// perspective (Top, Front, Left ... and free Orthographic) the plane
    /// goes through `from`, so the coordinate along the view's depth keeps
    /// the previous point's value and only the two in-view axes come from
    /// the pointer: a leg drawn in Front and continued in Left stays off
    /// the centre line. Perspective views, a fixed work plane, a locked
    /// preferred plane or no `from` keep the work plane's centre. Only the
    /// depth moves: the in-plane axes stay the work plane's, so Coordinate
    /// Rounding still steps from the grid's origin, not from `from`.
    pub(crate) fn placement_center(&self, from: Option<DVec3>) -> DVec3 {
        let mut center = self.workplane_center();
        let w = &self.editor.scene.workplane;
        if let Some(p) = from
            && self.camera.view != View::Perspective
            && !w.fixed
            && !self.units_preferences.lock_preferred
            && p.is_finite()
        {
            // The plane's normal axis: 0 XZ → Y, 1 YZ → X, 2 XY → Z.
            let depth = match self.actual_plane() {
                1 => 0,
                2 => 2,
                _ => 1,
            };
            center[depth] = p[depth];
        }
        center
    }
}
