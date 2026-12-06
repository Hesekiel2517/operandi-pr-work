//! Moving the work plane by hand (Work Plane spec WP-29..33, WP-71): the
//! command lines, their default keys' handlers and the Work Plane
//! Settings rows (Edit, Rotate, Offset). The maths is in
//! `operandi_core::workplane_edit`; every change is one
//! `Command::Workplane`, so one undo step (Jason, 2026-12-06).
use super::*;
use crate::commands::command_handlers::{Commands, on, on_words};
use operandi_core::workplane_edit as edit;

/// Each work plane command line and what it runs.
pub(crate) fn register(r: &mut Commands) {
    on(r, &["operandi.workPlane.alignToGeometry"], |a, _| {
        a.align_workplane_to_geometry()
    });
    on(r, &["operandi.workPlane.alignToView"], |a, _| {
        a.align_workplane_to_view()
    });
    on(r, &["operandi.workPlane.offsetToSurface"], |a, _| {
        a.offset_workplane_to_surface()
    });
    on_words(r, &["operandi.workPlane.walk"], |a, c| match c.rest.trim() {
        "out" | "" => a.walk_workplane(true),
        "in" => a.walk_workplane(false),
        _ => a.status = "Usage: operandi.workPlane.walk out|in".into(),
    });
    on_words(r, &["operandi.workPlane.rotate"], |a, c| {
        match axis_and_number(c.rest) {
            Some((axis, degrees)) => a.rotate_workplane(axis, degrees),
            None => a.status = "Usage: operandi.workPlane.rotate x|y|z <degrees>".into(),
        }
    });
    on_words(r, &["operandi.workPlane.offset"], |a, c| {
        match axis_and_number(c.rest) {
            Some((axis, metres)) => a.offset_workplane(axis, metres),
            None => a.status = "Usage: operandi.workPlane.offset x|y|z <metres>".into(),
        }
    });
    on_words(r, &["operandi.workPlane.edit"], |a, c| {
        let numbers: Vec<f64> = c
            .rest
            .split_whitespace()
            .map_while(|w| w.parse().ok())
            .collect();
        match numbers[..] {
            [cx, cy, cz, rx, ry, rz] => a.edit_workplane(
                DVec3::new(cx, cy, cz),
                DVec3::new(rx, ry, rz),
            ),
            _ => {
                a.status = "Usage: operandi.workPlane.edit <cx> <cy> <cz> <rx> <ry> <rz> (metres, degrees)"
                    .into()
            }
        }
    });
    // WP-30's keys: Shift+Page Up / Down turn 90 degrees about X / Z.
    on(r, &["Rotate Work Plane X"], |a, _| {
        a.rotate_workplane(0, QUARTER_TURN)
    });
    on(r, &["Rotate Work Plane Z"], |a, _| {
        a.rotate_workplane(2, QUARTER_TURN)
    });
    on(r, &["Walk Work Plane Out"], |a, _| a.walk_workplane(true));
    on(r, &["Walk Work Plane In"], |a, _| a.walk_workplane(false));
}

/// WP-30: the turn Shift+Page Up / Down make, in degrees.
const QUARTER_TURN: f64 = 90.;

/// "x 90" / "z -2.5": the axis (0 X, 1 Y, 2 Z) and the number.
fn axis_and_number(rest: &str) -> Option<(usize, f64)> {
    let mut words = rest.split_whitespace();
    let axis = match words.next()?.to_ascii_lowercase().as_str() {
        "x" | "0" => 0,
        "y" | "1" => 1,
        "z" | "2" => 2,
        _ => return None,
    };
    let number: f64 = words.next()?.parse().ok()?;
    (words.next().is_none() && number.is_finite()).then_some((axis, number))
}

impl Operandi {
    /// The plane as it acts now: the fixed one, or the automatic one on
    /// the view's major plane.
    fn current_workplane(&self) -> operandi_core::Workplane {
        let view_plane = self.units_preferences.view_plane(self.camera.basis().3);
        edit::effective(&self.editor.scene.workplane, view_plane)
    }
    /// Make `plane` the work plane (one undo step when it changes), show
    /// it, and say `what` happened.
    fn set_workplane(&mut self, plane: operandi_core::Workplane, what: &str) {
        if plane != self.editor.scene.workplane {
            self.run(Command::Workplane(plane));
        }
        self.show_workplane();
        self.status = what.into();
    }
    /// The surface point under the pointer and its normal facing the eye.
    fn surface_under_pointer(&self) -> Option<(DVec3, DVec3)> {
        let r = self.nav_rect();
        let p = self.nav_pointer.filter(|p| r.contains(*p))?;
        let (item, face, t) = self.pick_surface().pick(&self.camera, p, r)?;
        let (origin, direction) = self.camera.ray(p, r);
        let point = origin + direction.normalize() * t;
        let scene = &self.editor.scene;
        let mesh = &scene.item(item)?.mesh;
        let world = scene.world_matrix(item).ok()?;
        let normals = glam::DMat3::from_mat4(world).inverse().transpose();
        let normal = (normals * mesh.normal(face as usize)).normalize_or_zero();
        let normal = if normal.dot(direction) > 0. { -normal } else { normal };
        Some((point, normal))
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
        self.set_workplane(plane, &format!("Work plane turned {degrees}° about its {name}"));
    }
    /// `operandi.workPlane.offset` (WP-31).
    pub(crate) fn offset_workplane(&mut self, axis: usize, metres: f64) {
        let plane = edit::offset(&self.current_workplane(), axis, metres);
        let name = ["X", "Y", "Z"][axis.min(2)];
        self.set_workplane(plane, &format!("Work plane moved {metres} m along its {name}"));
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
            None => self.status = "Work plane: the values must be numbers".into(),
        }
    }
}

/// The Edit, Rotate and Offset rows of Work Plane Settings (WP-30..32).
/// Rotate and Offset keep their axis and amount between clicks.
pub(crate) fn settings_rows(app: &mut Operandi, ui: &mut Ui) {
    use crate::form::{Unit, rows};
    rows::section(ui, "Position and Rotation", false, |ui| {
        let (center, degrees) = edit::edit_values(&app.current_workplane());
        let (mut c, mut d) = (center, degrees);
        for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
            rows::number_keyed_d(
                ui,
                &format!("wp-center-{name}"),
                &format!("Center {name}"),
                &mut c[k],
                0.,
                Unit::Distance,
                -1e9..=1e9,
                "The work plane's origin, in world coordinates",
            );
        }
        for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
            rows::number_keyed_d(
                ui,
                &format!("wp-rotation-{name}"),
                &format!("Rotation {name}"),
                &mut d[k],
                0.,
                Unit::Angle,
                -360.0..=360.,
                "The work plane's turn from the world axes (Y applies first, then X, then Z)",
            );
        }
        if c != center || d != degrees {
            app.edit_workplane(c, d);
        }
    });
    rows::section(ui, "Rotate and Offset", false, |ui| {
        let id = ui.id().with("work-plane-moves");
        let (mut axis, mut angle, mut distance): (usize, f64, f64) =
            ui.data(|m| m.get_temp(id)).unwrap_or((0, QUARTER_TURN, 1.));
        let names = [(0, "X"), (1, "Y"), (2, "Z")];
        rows::choice_d(ui, "Axis", &mut axis, &0, &names, "The work plane's own axis to turn about or move along");
        rows::number_d(ui, "Angle", &mut angle, QUARTER_TURN, Unit::Angle, -360.0..=360., "How far Rotate turns the plane");
        if rows::button(ui, "Rotate").on_hover_text("Turn the work plane about its axis").clicked() {
            app.rotate_workplane(axis, angle);
        }
        rows::number_d(ui, "Distance", &mut distance, 1., Unit::Distance, -1e9..=1e9, "How far Offset moves the plane");
        if rows::button(ui, "Offset").on_hover_text("Move the work plane along its axis").clicked() {
            app.offset_workplane(axis, distance);
        }
        ui.data_mut(|m| m.insert_temp(id, (axis, angle, distance)));
    });
}
