//! Moving the work plane by hand (Work Plane spec WP-29..33, WP-71): the
//! handlers behind the command lines and default keys (registered in
//! `commands/work_plane_commands.rs`) and the Work Plane Settings rows
//! (Edit, Rotate, Offset). The maths is in
//! `operandi_core::workplane_edit`; every change is one
//! `Command::Workplane`, so one undo step (Jason, 2026-12-06).
use super::*;
use crate::commands::work_plane_commands::QUARTER_TURN;
use operandi_core::workplane_edit as edit;

impl Operandi {
    /// The plane as it acts now: the fixed one, or the automatic one on
    /// the view's major plane.
    pub(crate) fn current_workplane(&self) -> operandi_core::Workplane {
        let view_plane = self.units_preferences.view_plane(self.camera.basis().3);
        let mut plane = edit::effective(&self.editor.scene.workplane, view_plane);
        plane.center = self.workplane_center();
        plane
    }
    /// Make `plane` the work plane (one undo step when it changes) and say
    /// `what` happened. A placed plane shows its grid; back to automatic
    /// hides it, so the Work Plane button turns fully off.
    pub(crate) fn set_workplane(&mut self, plane: operandi_core::Workplane, what: &str) {
        if plane != self.editor.scene.workplane && !self.run_ok(Command::Workplane(plane)) {
            return;
        }
        self.status = what.into();
        if self.editor.scene.workplane == operandi_core::Workplane::default() {
            self.hide_automatic_workplane();
        } else {
            self.show_workplane();
        }
    }

    pub(crate) fn workplane_error(&mut self, message: &str) {
        self.status = message.into();
        self.last_failure = Some(message.into());
    }

    /// The surface point under the pointer and its normal facing the eye.
    fn surface_under_pointer(&self) -> Option<(DVec3, DVec3)> {
        if self.is_uv_view(self.active_view) {
            return None;
        }
        let r = self.nav_rect();
        let pointer = self
            .frame_ctx
            .as_ref()
            .map_or(self.nav_pointer, Context::pointer_hover_pos);
        let p = pointer.filter(|p| r.contains(*p))?;
        // WP-29 uses what the viewport shows, including Mesh Stack
        // results. The picked triangle does not need a Base Mesh index.
        let shown = self.editor.shown_display();
        let scene = shown.as_ref().unwrap_or(&self.editor.scene);
        self.surface_cache
            .get(scene, &self.subdivision_cache)
            .pick_point_normal(&self.camera, p, r)
    }
    /// `operandi.workPlane.alignToGeometry` (WP-29, Home): onto the
    /// surface under the pointer; nothing there does nothing.
    pub(crate) fn align_workplane_to_geometry(&mut self) {
        let fitted = self
            .surface_under_pointer()
            .and_then(|(p, n)| edit::on_surface(&self.current_workplane(), p, n));
        match fitted {
            Some(plane) => self.set_workplane(plane, "Work plane aligned to the surface"),
            None => self.status = "Align Work Plane to Geometry: point at a surface".into(),
        }
    }
    /// `operandi.workPlane.offsetToSurface` (WP-31, Alt+O): the centre to
    /// the surface point under the pointer, the axes kept.
    pub(crate) fn offset_workplane_to_surface(&mut self) {
        match self.surface_under_pointer() {
            Some((point, _)) => {
                let plane = edit::moved_to(&self.current_workplane(), point);
                self.set_workplane(plane, "Work plane moved to the surface");
            }
            None => self.status = "Offset Work Plane to Surface: point at a surface".into(),
        }
    }
    /// `operandi.workPlane.alignToView` (WP-29b, Ctrl+Home): facing the
    /// view through the point it orbits (provisional, WP-Q6).
    pub(crate) fn align_workplane_to_view(&mut self) {
        let (_, _, up, forward) = self.camera.basis();
        if let Some(plane) = edit::facing_view(forward, up, self.camera.target) {
            self.set_workplane(plane, "Work plane faces the view");
        }
    }
    /// `operandi.workPlane.rotate` (WP-30).
    pub(crate) fn rotate_workplane(&mut self, axis: usize, degrees: f64) {
        let plane = edit::rotated(&self.current_workplane(), axis, degrees);
        let name = ["X", "Y", "Z"][axis.min(2)];
        self.set_workplane(
            plane,
            &format!("Work plane turned {degrees}° about its {name}"),
        );
    }
    /// `operandi.workPlane.offset` (WP-31).
    pub(crate) fn offset_workplane(&mut self, axis: usize, metres: f64) {
        let plane = edit::offset(&self.current_workplane(), axis, metres);
        let name = ["X", "Y", "Z"][axis.min(2)];
        self.set_workplane(
            plane,
            &format!("Work plane moved {metres} m along its {name}"),
        );
    }
    /// `operandi.workPlane.walk` (WP-33, Page Up / Down): one grid step
    /// along the normal (provisional, WP-Q8: the view's grid spacing).
    pub(crate) fn walk_workplane(&mut self, out: bool) {
        let current = self.current_workplane();
        let step = crate::grid::spacing_along(
            &self.camera,
            self.nav_rect(),
            current.normal(),
            current.center,
        );
        let plane = edit::walked(&current, if out { step } else { -step });
        let way = if out { "out" } else { "in" };
        self.set_workplane(plane, &format!("Work plane walked {way} {step} m"));
    }
    /// `operandi.workPlane.edit` (WP-32): the typed centre (metres) and
    /// angles (degrees, Y then X then Z); all zero is automatic (WP-14).
    pub(crate) fn edit_workplane(&mut self, center: DVec3, degrees: DVec3) {
        match edit::from_edit_values(center, degrees) {
            Some(plane) => self.set_workplane(plane, "Work plane set"),
            None => self.workplane_error("Work plane: the values must be finite numbers"),
        }
    }
}

/// Limit for the settings' distance fields, in metres.
const MAX_SETTINGS_DISTANCE: f64 = 1e9;

/// One full turn in either direction in the settings' angle fields.
const MAX_SETTINGS_ANGLE: f64 = 360.;
/// Start the Offset control at one metre.
const DEFAULT_OFFSET_DISTANCE: f64 = 1.;

/// The Rotate, Offset and Edit rows of Work Plane Settings (WP-30..32),
/// in the reference's order (GS-20).
/// UIC-51/53/105: standard fields with commit/cancel and grouped rows.
/// An `Operandi` method so the window layout area needn't name the
/// viewport area (docs/AREA_DEPENDENCIES.md).
impl Operandi {
    pub(crate) fn work_plane_settings_rows(&mut self, ui: &mut Ui) {
        use crate::form::rows;
        rows::section(ui, "Rotate Work Plane", false, |ui| {
            rotate_settings(self, ui);
        });
        rows::section(ui, "Offset Work Plane", false, |ui| {
            offset_settings(self, ui);
        });
        rows::section(ui, "Edit Work Plane", false, |ui| {
            edit_settings(self, ui);
        });
    }
}

fn edit_settings(app: &mut Operandi, ui: &mut Ui) {
    use crate::form::{Unit, rows};
    let (center, degrees) = edit::edit_values(&app.editor.scene.workplane);
    let (mut c, mut d) = (center, degrees);
    let mut dragging = false;
    let mut started = false;
    for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
        let response = rows::number_d(
            ui,
            &format!("Center {name}"),
            &mut c[k],
            0.,
            Unit::Distance,
            -MAX_SETTINGS_DISTANCE..=MAX_SETTINGS_DISTANCE,
            "The work plane's origin, in world coordinates",
        );
        dragging |= response.dragged();
        started |= response.drag_started();
    }
    for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
        let response = rows::number_d(
            ui,
            &format!("Rotation {name}"),
            &mut d[k],
            0.,
            Unit::Angle,
            -MAX_SETTINGS_ANGLE..=MAX_SETTINGS_ANGLE,
            "The work plane's turn from the world axes (Y applies first, then X, then Z)",
        );
        dragging |= response.dragged();
        started |= response.drag_started();
    }
    // UIC-53/160: a live scrub runs the same command as a typed edit.
    // Reuse the gesture's undo step across frames.
    let id = ui.id().with("work-plane-edit-gesture");
    let gesture = ui.data_mut(|m| {
        if started {
            m.insert_temp(id, crate::colour_field::next_gesture());
        }
        if dragging {
            m.get_temp(id)
        } else {
            m.remove_temp::<u64>(id)
        }
    });
    if c != center || d != degrees {
        let previous = app.editor.history.undo_fold;
        app.editor.history.undo_fold = gesture.filter(|_| dragging).or(previous);
        app.execute(&format!(
            "operandi.workPlane.edit {} {} {} {} {} {}",
            c.x, c.y, c.z, d.x, d.y, d.z
        ));
        app.editor.history.undo_fold = previous;
    }
}

/// The plane's own axes, for Rotate and Offset.
const OWN_AXES: [(usize, &str); 3] = [(0, "X"), (1, "Y"), (2, "Z")];

/// The Axis dropdown of Rotate and of Offset; each keeps its own axis.
fn own_axis_row(ui: &mut Ui, key: &str, axis: &mut usize, tip: &str) {
    ui.push_id(key, |ui| {
        crate::form::rows::choice_d(ui, "Axis", axis, &0, &OWN_AXES, tip);
    });
}

fn rotate_settings(app: &mut Operandi, ui: &mut Ui) {
    use crate::form::{Unit, rows};
    let id = ui.id().with("work-plane-rotate");
    let (mut axis, mut angle): (usize, f64) =
        ui.data(|m| m.get_temp(id)).unwrap_or((0, QUARTER_TURN));
    own_axis_row(
        ui,
        "rotate",
        &mut axis,
        "The work plane's own axis to turn about",
    );
    rows::number_d(
        ui,
        "Angle",
        &mut angle,
        QUARTER_TURN,
        Unit::Angle,
        -MAX_SETTINGS_ANGLE..=MAX_SETTINGS_ANGLE,
        "How far Rotate turns the plane",
    );
    if rows::button(ui, "Rotate")
        .on_hover_text("Rotate the work plane about its axis")
        .clicked()
    {
        let name = OWN_AXES[axis].1;
        app.execute(&format!("operandi.workPlane.rotate {name} {angle}"));
    }
    ui.data_mut(|m| m.insert_temp(id, (axis, angle)));
}

fn offset_settings(app: &mut Operandi, ui: &mut Ui) {
    use crate::form::{Unit, rows};
    let id = ui.id().with("work-plane-offset");
    let (mut axis, mut distance): (usize, f64) = ui
        .data(|m| m.get_temp(id))
        .unwrap_or((0, DEFAULT_OFFSET_DISTANCE));
    own_axis_row(
        ui,
        "offset",
        &mut axis,
        "The work plane's own axis to move along",
    );
    rows::number_d(
        ui,
        "Distance",
        &mut distance,
        DEFAULT_OFFSET_DISTANCE,
        Unit::Distance,
        -MAX_SETTINGS_DISTANCE..=MAX_SETTINGS_DISTANCE,
        "How far Offset moves the plane",
    );
    if rows::button(ui, "Offset")
        .on_hover_text("Offset the work plane along its axis")
        .clicked()
    {
        let name = OWN_AXES[axis].1;
        app.execute(&format!("operandi.workPlane.offset {name} {distance}"));
    }
    ui.data_mut(|m| m.insert_temp(id, (axis, distance)));
}
