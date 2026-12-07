//! The grids a 3D view draws under the scene: the ground grid, the work
//! plane's grid, the ground axes and the zero lines of Top/Front/Side.
//! Was a section of `view_ui` (untangle batch 7).
use super::*;

impl Operandi {
    /// The view's grid layers, in drawing order, and the grid's line for
    /// View Information ("Ground XZ: 0.1 m minor").
    pub(super) fn view_grids(
        &self,
        ctx: &Context,
        r: Rect,
        plane: u8,
        plane_center: DVec3,
    ) -> (Vec<grid::PlaneGrid>, String) {
        let mut grids = Vec::new();
        // #807: a transparent playblast leaves the grid out.
        if self.playblast_matte().is_some() {
            return (grids, String::new());
        }
        // Show Grid / Show Work Plane (Viewport Properties > Visibility):
        // the work plane counts as moved once it is fixed or centred
        // off the origin. The work plane draws only while its own
        // display is on (Show Work Plane, off by default); it is never
        // folded into the ground grid.
        let drawing = self.display.settings.drawing;
        let work_plane_moved = {
            let w = &self.editor.scene.workplane;
            w.fixed || w.center != DVec3::ZERO
        };
        let work_plane_grid = self.viewport_preferences.workplane_display
            && drawing.work_plane_grid(work_plane_moved);
        let floor_grid = drawing.floor_grid(work_plane_moved, work_plane_grid);
        // A plane aligned onto a slanted selection draws turned (WP-01).
        let work_plane_turn = {
            let w = &self.editor.scene.workplane;
            w.rotation.filter(|_| w.fixed).map(|_| w.frame())
        };
        let grid_step = match (work_plane_grid, work_plane_turn) {
            (true, Some(frame)) => grid::spacing_along(&self.camera, r, frame.y_axis, plane_center),
            (true, None) => grid::spacing(&self.camera, r, plane, plane_center),
            (false, _) => grid::spacing(&self.camera, r, 0, DVec3::ZERO),
        };
        let grid_label = if work_plane_grid {
            format!("Work plane: {grid_step} m minor")
        } else if floor_grid {
            format!("Ground XZ: {grid_step} m minor")
        } else {
            "Grid hidden".into()
        };
        let fade = drawing.faded_grid;
        // Separate layers preserve ground visibility even when the
        // coincident workplane grid is made fully transparent.
        if floor_grid {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane: crate::camera::ground_plane(),
                    turn: None,
                    center: DVec3::ZERO,
                    axes: false,
                    workplane: false,
                    visible: true,
                    opacity: 1.,
                    zero_axes: false,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        if work_plane_grid || self.axes {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane,
                    turn: work_plane_turn,
                    center: plane_center,
                    axes: self.axes,
                    workplane: true,
                    visible: work_plane_grid,
                    opacity: f32::from(self.viewport_preferences.workplane_opacity) / 100.,
                    zero_axes: false,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        // Ground axes stay on world X/Z, independently of the active
        // construction plane and its display opacity. Draw over grid
        // lattices so a coincident workplane cannot wash out their tint.
        // Never add an idle Y axis; tool and corner-badge Y cues remain.
        // Top/Bottom: the zero lines below lie exactly on the ground axes
        // and replace them; their anti-aliased edges would otherwise let
        // the light tint show through the dark line.
        let zero_plane = if floor_grid {
            grid::view_zero_plane(&self.camera)
        } else {
            None
        };
        if self.ground_axes
            && drawing.grid_axes
            && zero_plane != Some(crate::camera::ground_plane())
        {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane: crate::camera::ground_plane(),
                    turn: None,
                    center: DVec3::ZERO,
                    axes: true,
                    workplane: false,
                    visible: false,
                    opacity: 1.,
                    zero_axes: false,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        // Top/Front/Side: a dark line through world zero on each of the
        // two axes the view shows, drawn last so it reads over the grid
        // and the tinted axes. Follows the grid's visibility.
        if let Some(plane) = zero_plane {
            grids.push(grid::PlaneGrid::new(
                &self.camera,
                r,
                grid::Display {
                    plane,
                    turn: None,
                    center: DVec3::ZERO,
                    axes: false,
                    workplane: false,
                    visible: false,
                    opacity: 1.,
                    zero_axes: true,
                    fade,
                },
                ctx.pixels_per_point(),
            ));
        }
        (grids, grid_label)
    }

    /// The view's background: a flat colour, the gradient or the
    /// environment's own gradient.
    pub(super) fn paint_view_background(&self, painter: &Painter, r: Rect) {
        // #807: a transparent playblast shoots over plain black and white.
        if let Some(matte) = self.playblast_matte() {
            painter.rect_filled(r, 0., matte);
            return;
        }
        match self.display.settings.drawing.background {
            view_display::Background::None => {
                painter.rect_filled(r, 0., palette::background());
            }
            view_display::Background::Gradient => {
                let (top, bottom) = (palette::background_top(), palette::background());
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(r.left_top(), top);
                mesh.colored_vertex(r.right_top(), top);
                mesh.colored_vertex(r.right_bottom(), bottom);
                mesh.colored_vertex(r.left_bottom(), bottom);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                painter.add(mesh);
            }
            view_display::Background::Environment => {
                self.paint_environment_background(painter, r);
            }
        }
    }
}
