//! Between the screen and a new shape's own numbers (#2306, WPT-10..16).
//! A shape's position and size run along the fixed work plane's axes, from
//! its centre; the camera, the snapping and the drawn handles are in the
//! world. Every Create tool converts here and nowhere else. With the
//! automatic work plane both are the same.
use crate::primitive_input::plane_normal;
use crate::*;
use glam::{DMat3, DMat4};

/// The plane number that lies in a fixed work plane, in its own axes: the
/// one whose normal is Y.
const OWN_GROUND: u8 = 0;

impl Operandi {
    fn shape_frame(&self) -> DMat4 {
        self.editor.scene.workplane_origin_frame()
    }
    /// A shape's position in the world.
    pub(crate) fn shape_to_world(&self, p: DVec3) -> DVec3 {
        self.shape_frame().transform_point3(p)
    }
    /// A world point in the shapes' axes.
    pub(crate) fn shape_from_world(&self, p: DVec3) -> DVec3 {
        let frame = self.shape_frame();
        if frame == DMat4::IDENTITY {
            return p;
        }
        // The axes are square and unit long, so the turn's transpose undoes it.
        DMat3::from_mat4(frame).transpose() * (p - frame.w_axis.truncate())
    }
    /// The world direction (unit long) of a shape's X, Y or Z.
    pub(crate) fn shape_axis(&self, axis: usize) -> DVec3 {
        self.shape_frame().col(axis).truncate()
    }
    /// The plane a shape is drawn on and its centre, in the shapes' axes.
    pub(crate) fn shape_plane(&self) -> (u8, DVec3) {
        if self.editor.scene.workplane.fixed {
            (OWN_GROUND, DVec3::ZERO)
        } else {
            (self.actual_plane(), self.workplane_center())
        }
    }
    /// A shape's point on screen.
    pub(crate) fn project_shape(&self, p: DVec3, r: Rect) -> Option<Pos2> {
        self.camera
            .project(self.shape_to_world(p), r)
            .map(|(at, _)| at)
    }
    /// `work_point` for shapes: the point under `pos` on `plane` through
    /// `center`, all in the shapes' axes, after Coordinate Rounding.
    pub(crate) fn shape_point(
        &self,
        pos: Pos2,
        r: Rect,
        plane: u8,
        center: DVec3,
    ) -> Option<DVec3> {
        let normal = self.shape_axis(plane_normal(plane));
        let at = self
            .camera
            .normal_point(pos, r, normal, self.shape_to_world(center))?;
        let step = self.rounding_step_at(at, r);
        let p = self.shape_from_world(at);
        Some(units_preferences::rounded_on_plane(p, plane, center, step))
    }
    /// `snap_placement` for a shape's point; `own` are its earlier ones.
    pub(crate) fn snap_shape_point(&mut self, p: DVec3, own: &[DVec3], r: Rect) -> DVec3 {
        let own: Vec<DVec3> = own.iter().map(|&q| self.shape_to_world(q)).collect();
        let at = self.snap_placement(self.shape_to_world(p), &own, r);
        self.shape_from_world(at)
    }
    /// SN2-41: where a side or arrow hauled along `axis` lands, as its
    /// coordinate on that axis. `at` is the unsnapped point; the search
    /// follows the pointer, `moved` pixels on from `start` (#1919).
    pub(crate) fn snap_shape_side(
        &mut self,
        at: DVec3,
        start: DVec3,
        moved: Vec2,
        axis: usize,
        r: Rect,
    ) -> f64 {
        let aim = self.snap_aim(self.shape_to_world(start), moved, r);
        let direction = self.shape_axis(axis);
        let on_line = self.shape_to_world(at);
        let snapped = self.snap_along_line(on_line, aim, direction, r);
        self.shape_from_world(snapped)[axis]
    }
}
