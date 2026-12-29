//! Viewport side of the Edit tab's wave 2 and 3 tools (Pen Slice, Curve
//! Slice, Primitive Slice; Polygon Axis Slice): presses, drags and their
//! overlays. Geometry and tool state live in `operandi_core::path_slice`
//! and `axis_slice`; every change goes through `Command::Preview`, so a
//! press-to-release is one tweak and Drop records one step (PS-16, AX-14).
use crate::*;
use operandi_core::primitive_slice_handles::{MIN_HALF_SIZE, ShapeHandle};
use operandi_core::{PrimitiveShape, PrimitiveSlice, ShapePlace};
use slice_view::GRAB;

/// Screen points the pointer must move off a press before it counts as a
/// drag (direction locks, SNH-Q01).
const CLICK_MOVE: f32 = 3.;

/// A wave 2 or 3 drag in progress.
#[derive(Clone)]
pub enum PathDrag {
    /// Pen or Curve Slice: point `index` follows the pointer on the plane;
    /// `start` is the press (a release where it began is a click).
    Point { index: usize, start: Pos2 },
    /// Primitive Slice: drawing the shape from `anchor` (the press on the
    /// face), from its centre or from a corner.
    Shape {
        anchor: DVec3,
        start: Pos2,
        from_center: bool,
    },
    /// Primitive Slice: one of the drawn shape's handles, from the shape as
    /// it was at the press.
    ShapeHandle {
        handle: ShapeHandle,
        start: Pos2,
        base: Box<PrimitiveSlice>,
    },
    /// Primitive Slice: a press off the handles moved the drawn shape
    /// there. More movement changes nothing (PSH-30).
    ShapeMoved,
    /// Polygon Axis Slice: Offset follows the drag (AX-13): sideways moves
    /// world axis `right.0`, up/down moves `up.0` (each with its sign).
    Offset {
        start: Pos2,
        from: DVec3,
        right: (usize, f64),
        up: (usize, f64),
        metres_per_pixel: f64,
    },
}

/// The world axis closest to `v`, with its sign, skipping `not`.
fn nearest_axis(v: DVec3, not: Option<usize>) -> (usize, f64) {
    (0..3)
        .filter(|&a| Some(a) != not)
        .map(|a| (a, v[a]))
        .max_by(|x, y| x.1.abs().total_cmp(&y.1.abs()))
        .map_or((0, 1.), |(a, c)| (a, c.signum()))
}

impl Operandi {
    /// The drawing plane of Pen and Curve Slice: fixed by the first point
    /// (its normal is kept in the tool), else the plane the view draws on.
    fn path_slice_plane(&self, p: &Parameters, tool: Tool) -> DVec3 {
        let (points, normal) = match tool {
            Tool::PenSlice => (&p.slice.pen_slice.points, p.slice.pen_slice.plane_normal),
            _ => (
                &p.slice.curve_slice.points,
                p.slice.curve_slice.plane_normal,
            ),
        };
        if points.is_empty() {
            self.camera.plane_normal(self.actual_plane())
        } else {
            normal
        }
    }

    /// Pen Slice's snaps, the Pen's (SN2-34..37): `at` snapped to the
    /// active targets, the path's other points among them, then its
    /// segment from the point before locked to a direction. `dragged` is
    /// the point being moved (None: a new one after the last).
    fn pen_slice_snap(
        &mut self,
        points: &[DVec3],
        dragged: Option<usize>,
        at: DVec3,
        normal: DVec3,
        lock: bool,
        r: Rect,
    ) -> DVec3 {
        // The path's points aren't mesh points, so nothing travelling with
        // the drag is a mesh target (a point dragged onto a vertex must
        // stay snapped to it on the next frame); the dragged point itself
        // is left out of `own`.
        let own: Vec<DVec3> = points
            .iter()
            .enumerate()
            .filter(|&(i, _)| Some(i) != dragged)
            .map(|(_, &p)| p)
            .collect();
        let from_index = match dragged {
            Some(i) => i.checked_sub(1),
            None => points.len().checked_sub(1),
        };
        let path = crate::snap_kinds::Path {
            from: from_index.and_then(|i| points.get(i)).copied(),
            before: from_index
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| points.get(i))
                .copied(),
            normal,
        };
        self.snap_path_point(at, None, &own, &path, lock, r)
    }

    /// CSN-01..05: a Curve Slice point at the work-plane point `at`,
    /// snapped to the active targets in range (mesh and visible background
    /// points, edges, the grid) with the target's full 3D position;
    /// unchanged with snapping off or nothing in range. The curve's own
    /// points aren't targets (not measured).
    fn curve_slice_snap(&mut self, at: DVec3, r: Rect) -> DVec3 {
        self.snap_draw_point(at, &[], &[], None, r).unwrap_or(at)
    }

    pub(crate) fn path_slice_press(
        &mut self,
        tool: Tool,
        mut p: Parameters,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
    ) -> Option<PathDrag> {
        match tool {
            Tool::PenSlice | Tool::CurveSlice => {
                let points = if tool == Tool::PenSlice {
                    &p.slice.pen_slice.points
                } else {
                    &p.slice.curve_slice.points
                };
                let hit = points
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &w)| Some((i, self.camera.project(w, r)?.0.distance(pos))))
                    .filter(|(_, d)| *d <= GRAB)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((index, _)) = hit {
                    return Some(PathDrag::Point { index, start: pos });
                }
                let normal = self.path_slice_plane(&p, tool);
                let Some(at) = self.work_point_along(pos, r, normal, self.workplane_center())
                else {
                    self.status =
                        format!("{}: the view is edge-on to the work plane", tool.label());
                    return None;
                };
                let index = if tool == Tool::PenSlice {
                    // DSN-07: a placed point snaps as a dragged one does.
                    self.snap_session = Default::default();
                    let at =
                        self.pen_slice_snap(&p.slice.pen_slice.points, None, at, normal, false, r);
                    let o = &mut p.slice.pen_slice;
                    o.plane_normal = normal;
                    o.points.push(at);
                    o.points.len() - 1
                } else {
                    // CSN-02: each clicked point snaps on its own.
                    self.snap_session = Default::default();
                    let at = self.curve_slice_snap(at, r);
                    let o = &mut p.slice.curve_slice;
                    o.plane_normal = normal;
                    o.points.push(at);
                    o.points.len() - 1
                };
                self.slice_publish(p);
                Some(PathDrag::Point { index, start: pos })
            }
            Tool::PrimitiveSlice => self.primitive_slice_press(p, pos, r, mods),
            Tool::AxisSlice => {
                // AXR-02/06/07: a press starts the tool. A plain click cuts
                // at the remembered values; a drag carries on from the
                // remembered Offset.
                if !p.slice.axis_slice.started {
                    p.slice.axis_slice.started = true;
                    if !self.slice_publish(p.clone()) {
                        return None;
                    }
                }
                let (_, right, up, _) = self.camera.basis();
                let right = nearest_axis(right, None);
                let up = nearest_axis(up, Some(right.0));
                let centre = self
                    .axis_slice_box()
                    .map_or(DVec3::ZERO, |(lo, hi)| (lo + hi) / 2.);
                let metres_per_pixel = self.camera.metres_per_pixel(centre, r).unwrap_or(0.01);
                Some(PathDrag::Offset {
                    start: pos,
                    from: p.slice.axis_slice.offset,
                    right,
                    up,
                    metres_per_pixel,
                })
            }
            _ => None,
        }
    }

    /// A press with Primitive Slice: the first one on a face starts drawing
    /// the shape. After that it takes a handle, or moves the shape's middle
    /// to the pointer (PSH-30).
    fn primitive_slice_press(
        &mut self,
        mut p: Parameters,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
    ) -> Option<PathDrag> {
        let o = &mut p.slice.primitive_slice;
        if let Some(handle) = self.primitive_slice_handle_at(o, pos, r) {
            return Some(PathDrag::ShapeHandle {
                handle,
                start: pos,
                base: o.clone(),
            });
        }
        let on_face = self.path_slice_face_hit(pos, r);
        if let Some(place) = o.place {
            // Off the mesh it slides in its own plane.
            let place = match on_face {
                Some((at, normal)) => ShapePlace::on(at, normal),
                None => ShapePlace {
                    center: self.ray_on_plane(pos, r, place.center, place.normal)?,
                    ..place
                },
            };
            o.place = Some(place);
            o.held = o.lazy_apply;
            self.slice_publish(p);
            return Some(PathDrag::ShapeMoved);
        }
        let Some((anchor, normal)) = on_face else {
            self.status = "Primitive Slice: click on a face of the mesh".into();
            return None;
        };
        o.place = Some(ShapePlace::on(anchor, normal));
        o.held = o.lazy_apply;
        // PSH-12: a circle is always drawn from its middle.
        let circle = o.shape == PrimitiveShape::Circle;
        let from_center = mods.ctrl || o.edit_from_center || circle;
        self.slice_publish(p);
        Some(PathDrag::Shape {
            anchor,
            start: pos,
            from_center,
        })
    }

    /// The point and world normal of the face under `pos` on the active
    /// mesh.
    fn path_slice_face_hit(&self, pos: Pos2, r: Rect) -> Option<(DVec3, DVec3)> {
        let surface = self.pick_surface();
        let (item, face, depth) = surface.pick(&self.camera, pos, r)?;
        let active = self.editor.scene.active()?;
        if active.id != item {
            return None;
        }
        let mesh = &active.mesh;
        if face as usize >= mesh.faces.len() || mesh.is_polyline(face as usize) {
            return None;
        }
        let (o, d) = self.camera.ray(pos, r);
        let at = o + d * depth;
        let matrix = self.editor.scene.world_matrix(active.id).ok()?;
        let normal = matrix
            .inverse()
            .transpose()
            .transform_vector3(mesh.normal(face as usize))
            .normalize_or_zero();
        (normal.length() > 0.5).then_some((at, normal))
    }

    /// Polygon Axis Slice's box: the world bounds of the base scene's
    /// selected polygons (all when none).
    fn axis_slice_box(&self) -> Option<(DVec3, DVec3)> {
        let live = self.editor.session.live.as_ref()?;
        let item = live.base.active()?;
        let world = live.base.world_matrix(item.id).ok()?;
        let faces = if live.base.selection.mode == Mode::Polygon {
            live.base.selection.faces.clone()
        } else {
            Default::default()
        };
        operandi_core::axis_slice_bounds(&item.mesh, world, &faces)
    }

    pub(crate) fn path_slice_drag(&mut self, drag: &PathDrag, pos: Pos2, r: Rect, mods: Modifiers) {
        let Some(tool) = self.slice_tool() else {
            return;
        };
        let Some(mut p) = self.slice_params() else {
            return;
        };
        let _ = mods;
        match *drag {
            PathDrag::ShapeMoved => return,
            PathDrag::ShapeHandle {
                handle,
                start,
                ref base,
            } => {
                let Some(mut o) = self.primitive_slice_handle_drag(base, handle, start, pos, r)
                else {
                    return;
                };
                o.held = o.lazy_apply;
                *p.slice.primitive_slice = o;
            }
            PathDrag::Point { index, start } => {
                let normal = self.path_slice_plane(&p, tool);
                let Some(at) = self.work_point_along(pos, r, normal, self.workplane_center())
                else {
                    return;
                };
                if tool == Tool::PenSlice {
                    // SNH-Q01: locks act once the pointer has moved off the
                    // press, never on a plain click.
                    let lock = pos.distance(start) >= CLICK_MOVE;
                    let points = &p.slice.pen_slice.points;
                    let at = self.pen_slice_snap(points, Some(index), at, normal, lock, r);
                    let o = &mut p.slice.pen_slice;
                    match o.points.get_mut(index) {
                        Some(q) if *q != at => *q = at,
                        _ => return,
                    }
                } else {
                    // CSN-04/05: a new point dragged out, or an existing
                    // one dragged, snaps where it is.
                    let at = self.curve_slice_snap(at, r);
                    match p.slice.curve_slice.points.get_mut(index) {
                        Some(q) if *q != at => *q = at,
                        _ => return,
                    }
                }
            }
            PathDrag::Shape {
                anchor,
                start,
                from_center,
            } => {
                if pos.distance(start) < 3. {
                    return;
                }
                let o = &mut p.slice.primitive_slice;
                let Some(place) = o.place else {
                    return;
                };
                let (ro, rd) = self.camera.ray(pos, r);
                let denom = place.normal.dot(rd);
                if denom.abs() < 1e-9 {
                    return;
                }
                let at = ro + rd * (place.normal.dot(anchor - ro) / denom);
                let (x, y) = (place.x_axis, place.y_axis());
                let (dx, dy) = ((at - anchor).dot(x), (at - anchor).dot(y));
                let (sx, sy) = (
                    if dx < 0. { -1. } else { 1. },
                    if dy < 0. { -1. } else { 1. },
                );
                let (mut hx, mut hy) = if from_center {
                    (dx.abs(), dy.abs())
                } else {
                    (dx.abs() / 2., dy.abs() / 2.)
                };
                if o.shape == PrimitiveShape::Circle {
                    o.radius = dx.hypot(dy).max(MIN_HALF_SIZE);
                } else {
                    if o.edit_from_center {
                        // PSH-11: always square or round.
                        (hx, hy) = (hx.max(hy), hx.max(hy));
                    }
                    o.half_x = hx.max(MIN_HALF_SIZE);
                    o.half_y = hy.max(MIN_HALF_SIZE);
                }
                let center = if from_center {
                    anchor
                } else {
                    anchor + x * sx * hx + y * sy * hy
                };
                o.place = Some(ShapePlace { center, ..place });
                o.held = o.lazy_apply;
            }
            PathDrag::Offset {
                start,
                from,
                right,
                up,
                metres_per_pixel,
            } => {
                let o = &mut p.slice.axis_slice;
                let mut offset = from;
                offset[right.0] += (pos.x - start.x) as f64 * metres_per_pixel * right.1;
                offset[up.0] -= (pos.y - start.y) as f64 * metres_per_pixel * up.1;
                if o.offset == offset {
                    return;
                }
                o.offset = offset;
            }
        }
        self.slice_publish(p);
    }

    /// The drag ended: Lazy Apply cuts now.
    pub(crate) fn path_slice_release(&mut self, drag: &PathDrag) {
        let shape = matches!(
            drag,
            PathDrag::Shape { .. } | PathDrag::ShapeHandle { .. } | PathDrag::ShapeMoved
        );
        if shape
            && let Some(mut p) = self.slice_params()
            && p.slice.primitive_slice.held
        {
            p.slice.primitive_slice.held = false;
            self.slice_publish(p);
        }
    }

    /// Remove Last Point (Pen and Curve Slice's Tool Properties button).
    pub(crate) fn path_slice_remove_last(&mut self, tool: Tool) {
        let Some(mut p) = self.slice_params() else {
            return;
        };
        let removed = match tool {
            Tool::PenSlice => p.slice.pen_slice.points.pop(),
            Tool::CurveSlice => p.slice.curve_slice.points.pop(),
            _ => None,
        };
        if removed.is_some() {
            self.slice_publish(p);
            self.editor.end_tweak();
        }
    }

    fn polyline(
        &self,
        painter: &egui::Painter,
        r: Rect,
        points: &[DVec3],
        closed: bool,
        stroke: Stroke,
    ) {
        let screen: Vec<Option<Pos2>> = points
            .iter()
            .map(|&w| self.camera.project(w, r).map(|(q, _)| q))
            .collect();
        for w in screen.windows(2) {
            if let (Some(a), Some(b)) = (w[0], w[1]) {
                painter.line_segment([a, b], stroke);
            }
        }
        if closed
            && screen.len() >= 3
            && let (Some(Some(a)), Some(Some(b))) = (screen.last(), screen.first())
        {
            painter.line_segment([*a, *b], stroke);
        }
    }

    pub(crate) fn draw_path_slice(
        &self,
        painter: &egui::Painter,
        r: Rect,
        tool: Tool,
        p: &Parameters,
    ) {
        let bar = theme::viewport::slice_bar();
        let point = theme::viewport::slice_point();
        match tool {
            Tool::PenSlice | Tool::CurveSlice => {
                let (controls, path, closed) = if tool == Tool::PenSlice {
                    let o = &p.slice.pen_slice;
                    (o.points.clone(), o.points.clone(), o.closed)
                } else {
                    let o = &p.slice.curve_slice;
                    (o.points.clone(), o.sampled(), o.closed)
                };
                self.polyline(painter, r, &path, closed, Stroke::new(1.5f32, point));
                for &w in &controls {
                    if let Some((q, _)) = self.camera.project(w, r) {
                        painter.circle_filled(q, 4., point);
                    }
                }
                // The next segment, from the last point to the pointer.
                if let (Some(&last), Some(h)) = (controls.last(), painter.ctx().pointer_hover_pos())
                    && r.contains(h)
                    && let Some((a, _)) = self.camera.project(last, r)
                {
                    painter.extend(egui::Shape::dashed_line(
                        &[a, h],
                        Stroke::new(1.0f32, point),
                        4.,
                        3.,
                    ));
                }
            }
            Tool::PrimitiveSlice => {
                let o = &p.slice.primitive_slice;
                let width = if o.held { 1.0f32 } else { 1.5 };
                for path in o.paths() {
                    self.polyline(painter, r, &path.points, true, Stroke::new(width, bar));
                }
                self.draw_primitive_slice_handles(painter, r, o);
            }
            Tool::AxisSlice => {
                let o = &p.slice.axis_slice;
                // Planes only once a click or drag has cut them (#1694):
                // before that, Drop keeps nothing, so none are drawn.
                if !o.started {
                    return;
                }
                let Some((lo, hi)) = self.axis_slice_box() else {
                    return;
                };
                let planes = operandi_core::axis_slice_planes(lo, hi, o);
                let stroke = Stroke::new(if o.hold { 1.0f32 } else { 1.5 }, bar);
                for (axis, list) in planes.iter().enumerate() {
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    for &x in list {
                        // The plane's rectangle across the box.
                        let corner = |a: f64, b: f64| {
                            let mut c = DVec3::ZERO;
                            c[axis] = x;
                            c[u] = a;
                            c[v] = b;
                            c
                        };
                        let rect = [
                            corner(lo[u], lo[v]),
                            corner(hi[u], lo[v]),
                            corner(hi[u], hi[v]),
                            corner(lo[u], hi[v]),
                        ];
                        self.polyline(painter, r, &rect, true, stroke);
                    }
                }
            }
            _ => {}
        }
    }
}
