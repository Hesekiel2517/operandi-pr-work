//! Element Move's handle: it shows on the element held by a click or a
//! drag, and its arrows, plane circles and middle box move that element
//! (EMV-34..37, `element-move-2026-12-26`).
use super::*;

/// How a handle part limits the move.
enum Along {
    Axis(DVec3),
    /// The plane with this normal.
    Plane(DVec3),
    Free,
}

impl Operandi {
    /// Where the held element's handle was at the grab, with the world's
    /// axes; `None` with nothing held, in a UV view and in Topology Pen.
    pub(super) fn element_handle_frame(&self) -> Option<operandi_core::ActionFrame> {
        if !self.element_move_live() {
            return None;
        }
        let held = self.editor.held_element()?;
        let center = held.tweak_at.filter(|_| held.uv.is_none())?;
        // Between drags the live offset is back at zero, so the handle's
        // whole way is in the frame.
        let live = self.editor.session.live.as_ref()?;
        Some(operandi_core::ActionFrame {
            center: center + held.delta - live.params.delta,
            basis: glam::DMat3::IDENTITY,
        })
    }

    /// EMV-34/37: three arrows, three plane circles and, with Center Handle
    /// on, the middle box.
    pub(super) fn element_handles(&self, r: Rect) -> Vec<(usize, Pos2, Pos2, String)> {
        if self.element_handle_frame().is_none() {
            return Vec::new();
        }
        let center = self.transform_handle_center();
        let Some((origin, _)) = self.camera.project(center, r) else {
            return Vec::new();
        };
        self.handle_origin.set(Some(center));
        let size = plane_handles::ARROW_PIXELS * self.note_handle_scale(center);
        let mut out = Vec::new();
        for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
            let direction = self.handle_axis(axis);
            if let Some((_, arrow)) = self.handle_arrow(center, direction, size, r) {
                out.push((axis, origin, origin + arrow, format!("Move {name}")));
            }
        }
        out.extend(self.plane_handles(Tool::Tweak, r));
        if self.tweak_options().center_handle {
            out.push((FREE_HANDLE, origin, origin, "Free move".into()));
        }
        out
    }

    /// A press on the handle takes up the held element again, so Position
    /// keeps counting from where it was grabbed.
    pub(super) fn element_handle_press(&mut self, p: Pos2, r: Rect) -> Option<input::GestureKind> {
        self.element_handle_frame()?;
        let id = self.handle_hit(p, r)?;
        let held = self.editor.held_element_params()?;
        self.clear_fields();
        Some(input::GestureKind::Handle(id, held, Tool::Tweak))
    }

    /// One sample of a handle drag. `base` holds the element and its offset
    /// at the press.
    pub(super) fn update_element_handle(
        &mut self,
        id: usize,
        base: Parameters,
        start: Pos2,
        p: Pos2,
        r: Rect,
    ) {
        let (Some(grab), Some(at)) = (base.tweak, base.tweak_at) else {
            return;
        };
        let place = at + base.delta;
        let along = if id < 3 {
            Along::Axis(DVec3::AXES[id])
        } else if is_plane_handle(id) {
            Along::Plane(DVec3::AXES[plane_handles::plane_normal_axis(id)])
        } else if self.handle_constrain {
            // HM-61: Ctrl keeps the box to one work-plane axis.
            let Some(axis) = self.haul_lock_axis(p - start) else {
                return;
            };
            Along::Axis(axis.normalize_or_zero())
        } else {
            Along::Free
        };
        let moved = match along {
            Along::Axis(axis) => self
                .camera
                .axis_drag(place, axis, start, p, r)
                .map(|t| axis * t),
            Along::Plane(normal) => self.plane_drag(place, normal, start, p, r),
            Along::Free => self.camera.view_plane_drag(place, start, p, r),
        };
        let Some(mut moved) = moved else {
            return;
        };
        // SN-12: the handle snaps; the held element's points aren't targets.
        let own = self.grabbed_item(grab.item).map(|item| {
            let held = std::iter::once(grab.element).chain(base.tweak_more.iter().copied());
            held.filter_map(|e| e.points(&item.mesh).ok())
                .flatten()
                .collect()
        });
        if let Some(target) = self.snap_point(place + moved, own, r) {
            let to = target - place;
            moved = match along {
                Along::Axis(axis) => axis * to.dot(axis),
                Along::Plane(normal) => to.reject_from_normalized(normal),
                Along::Free => to,
            };
        }
        if !self.resume_held_element() {
            return;
        }
        let mut params = base;
        params.delta += moved;
        self.run(Command::Preview(params));
        self.clear_fields();
    }

    /// Goes back to the grab of the held element at a handle drag's first
    /// sample; later samples are already there.
    fn resume_held_element(&mut self) -> bool {
        let live = self.editor.session.live.as_ref();
        if live.is_some_and(|l| l.params.tweak.is_some()) {
            return true;
        }
        self.run_ok(Command::ContinueTransformStep)
    }

    /// The world move between two pointer places on the plane through
    /// `center` with `normal`; `None` when it is seen edge-on.
    fn plane_drag(
        &self,
        center: DVec3,
        normal: DVec3,
        from: Pos2,
        to: Pos2,
        r: Rect,
    ) -> Option<DVec3> {
        let hit = |q: Pos2| {
            let (origin, direction) = self.camera.ray(q, r);
            let along = direction.dot(normal);
            (along.abs() > 1e-9)
                .then(|| origin + direction * ((center - origin).dot(normal) / along))
        };
        Some((hit(to)? - hit(from)?).reject_from_normalized(normal))
    }

    /// The end of a press on an element: a drag is one step, and a press
    /// that moved nothing holds the element where it is (EMV-33/34).
    pub(super) fn release_element(&mut self, pick: &tweak_view::TweakPick, moved: bool) {
        let live = self.editor.session.live.as_ref();
        let Some(mut params) = live.map(|l| l.params.clone()) else {
            return;
        };
        if !moved {
            // Keep the status line: it can say why nothing moved.
            let status = std::mem::take(&mut self.status);
            params.tweak = Some(pick.grab);
            params.tweak_more.clone_from(&pick.more);
            params.tweak_at = Some(pick.at);
            params.delta = DVec3::ZERO;
            let held = self.run_ok(Command::Preview(params));
            if held {
                self.run(Command::CommitViewportTransformStep);
            }
            self.status = status;
            return;
        }
        self.run(Command::CommitViewportTransformStep);
    }
}
