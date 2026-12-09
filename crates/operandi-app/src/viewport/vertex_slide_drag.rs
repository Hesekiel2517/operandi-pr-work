//! Vertex Slide's edge arrows (GitHub #586; research
//! vertex-slide-edge-choice v0.2, VS-EDGE-11..18). The first-selected
//! point shows an arrow along each of its edges; pressing one and dragging
//! slides along that arrow's edge for the whole drag, by the drag's part
//! along the arrow on screen, in Percent. The tool's Direction becomes the
//! edge's world direction, so every selected point slides along its own
//! edge that heads most that way (VS-EDGE-02/04, the core's rule). Each
//! new press keeps the last slide and starts a new one from where the
//! points are (VS-EDGE-15). It used to show one arrow, along the first
//! edge in the mesh's edge list, so a sphere point only ever slid one way.
//!
//! The point also has a green arrow along its normal (VS-EDGE-12); its
//! drag moves each point along its own normal in Distance (VS-EDGE-16).
use super::*;
use operandi_core::vertex_commands::{VertexSlideHandleFrame, vertex_slide_handle_frame};
use std::sync::Arc;

/// The normal arrow's handle id (VS-EDGE-12), listed before the edge
/// arrows so a press on the point itself takes it.
pub(crate) const VERTEX_SLIDE_NORMAL_HANDLE: usize = 60;

/// The first edge arrow's handle id; edge `i` is `VERTEX_SLIDE_EDGE_HANDLE + i`.
/// Clear of the plane (13..16) and precision (40..50) handles.
pub(crate) const VERTEX_SLIDE_EDGE_HANDLE: usize = 61;
/// A pole can have dozens of edges; only the first ones get an arrow.
const MOST_EDGE_ARROWS: usize = 32;
/// How long an edge arrow is on screen at the default handle size, in
/// points: as the tool's other arrows.
const EDGE_ARROW_POINTS: f32 = 72.;
/// VS-EDGE-11: an arrow never reaches the neighbour; at most this share of
/// its edge on screen (about three quarters measured on a sphere).
const EDGE_ARROW_MOST_SHARE: f32 = 0.75;

/// Whether `id` is one of Vertex Slide's arrows (normal or edge).
pub(crate) fn is_vertex_slide_handle(id: usize) -> bool {
    id == VERTEX_SLIDE_NORMAL_HANDLE || is_vertex_slide_edge_handle(id)
}

/// Whether `id` is one of Vertex Slide's edge arrows.
pub(crate) fn is_vertex_slide_edge_handle(id: usize) -> bool {
    (VERTEX_SLIDE_EDGE_HANDLE..VERTEX_SLIDE_EDGE_HANDLE + MOST_EDGE_ARROWS).contains(&id)
}

impl Operandi {
    pub(super) fn vertex_slide_frame_in(&self, scene: &Scene) -> Option<VertexSlideHandleFrame> {
        let l = self.editor.session.live.as_ref()?;
        if l.tool != Tool::VertexSlide {
            return None;
        }
        let symmetry = self.editor.active_symmetry();
        let pick = operandi_core::handle_pick(l.tool);
        vertex_slide_handle_frame(scene, symmetry, pick)
    }

    fn vertex_slide_base_frame(
        &self,
        live: &operandi_core::Live,
    ) -> Option<Arc<VertexSlideHandleFrame>> {
        if live.tool != Tool::VertexSlide {
            return None;
        }
        let symmetry = self.editor.active_symmetry();
        let pick = operandi_core::handle_pick(Tool::VertexSlide);
        self.vertex_frame_memo
            .slide
            .get_with(&live.base, (symmetry, pick), || {
                vertex_slide_handle_frame(&live.base, symmetry, pick).map(Arc::new)
            })
    }

    /// The normal arrow and edge arrows (id, from, tip, label) of the
    /// first-selected point (VS-EDGE-11/12, VS-EDGE-18). Arrows seen
    /// end-on are left out.
    pub(super) fn vertex_slide_edge_handles(&self, r: Rect) -> Vec<(usize, Pos2, Pos2, String)> {
        // UIC-77, VS-EDGE-15: live handles follow the displayed point during a drag or orbit.
        let Some(frame) = self.vertex_slide_frame_in(&self.editor.scene) else {
            return Vec::new();
        };
        let at = frame.position;
        let pixels = EDGE_ARROW_POINTS * self.handle_scale_at(at);
        let normal = frame
            .normal
            .and_then(|n| self.handle_arrow(at, n, pixels, r))
            .map(|(from, arrow)| {
                (
                    VERTEX_SLIDE_NORMAL_HANDLE,
                    from,
                    from + arrow,
                    "Normal".to_string(),
                )
            });
        let edges = frame
            .edges
            .into_iter()
            .take(MOST_EDGE_ARROWS)
            .enumerate()
            .filter_map(|(i, (_, direction, length))| {
                let (from, arrow) = self.handle_arrow(at, direction, pixels, r)?;
                let (end, _) = self.camera.project(at + direction * length, r)?;
                let most = (end - from).length() * EDGE_ARROW_MOST_SHARE;
                let arrow = if arrow.length() > most {
                    arrow * (most / arrow.length())
                } else {
                    arrow
                };
                Some((
                    VERTEX_SLIDE_EDGE_HANDLE + i,
                    from,
                    from + arrow,
                    "Edge".into(),
                ))
            });
        normal.into_iter().chain(edges).collect()
    }

    /// An edge slot can be reused when an edge collapses or a point welds.
    /// Highlight it during a drag only while it still identifies the pressed edge.
    pub(super) fn vertex_slide_edge_still_grabbed(&self, id: usize) -> bool {
        let Some(live) = self.editor.session.live.as_ref() else {
            return false;
        };
        let (Some(base), Some(preview)) = (live.base.active(), self.editor.scene.active()) else {
            return false;
        };
        if base.id != preview.id || base.mesh.vertices.len() != preview.mesh.vertices.len() {
            return false; // Welding can renumber all vertex indices.
        }
        let edge_at = |frame: &VertexSlideHandleFrame| {
            let &(neighbour, _, _) = frame.edges.get(id.checked_sub(VERTEX_SLIDE_EDGE_HANDLE)?)?;
            Some((frame.vertex, neighbour))
        };
        self.vertex_slide_base_frame(live)
            .and_then(|base| edge_at(&base))
            .is_some_and(|pressed| {
                self.vertex_slide_frame_in(&self.editor.scene)
                    .and_then(|preview| edge_at(&preview))
                    == Some(pressed)
            })
    }

    /// The press on an arrow, before the drag: a slide already made
    /// is kept and a new one starts from where the points are now
    /// (VS-EDGE-15).
    pub(super) fn vertex_slide_press(&mut self, l: &operandi_core::Live) {
        if l.tool == Tool::VertexSlide && self.editor.scene != l.base {
            self.run(Command::Continue);
        }
    }

    /// One sample of a drag on arrow `id`. An edge arrow slides along its
    /// edge (VS-EDGE-14), whichever way the pointer goes, in Percent; the
    /// normal arrow moves the points along their normals, in Distance
    /// (VS-EDGE-16). Either by the drag's part along the arrow.
    pub(super) fn update_vertex_slide_drag(
        &mut self,
        id: usize,
        base: Parameters,
        start: Pos2,
        p: Pos2,
        r: Rect,
    ) {
        // The edges as they were when the drag began (the press made
        // that the base).
        let frame = self
            .editor
            .session
            .live
            .as_ref()
            .and_then(|l| self.vertex_slide_base_frame(l));
        let Some(frame) = frame else {
            return;
        };
        let along_normal = id == VERTEX_SLIDE_NORMAL_HANDLE;
        let picked = if along_normal {
            frame.normal.map(|n| (n, 1.))
        } else {
            id.checked_sub(VERTEX_SLIDE_EDGE_HANDLE).and_then(|i| {
                frame
                    .edges
                    .get(i)
                    .map(|&(_, direction, length)| (direction, length))
            })
        };
        let Some((direction, length)) = picked else {
            return;
        };
        // As the axis arrows (#40): the distance along the edge's line to
        // where the pointer ray passes; a screen-scaled drag when the edge
        // runs into the view.
        let amount = self
            .camera
            .axis_drag(frame.position, direction, start, p, r)
            .unwrap_or_else(|| {
                let (_, right, up, _) = self.camera.basis();
                let screen = vec2(direction.dot(right) as f32, -direction.dot(up) as f32);
                let pixels = (p - start).dot(screen) / screen.length_sq().max(0.001);
                pixels as f64 * self.camera.distance / (r.height() as f64 * 0.9)
            });
        let mut params = base;
        params.delta = direction;
        params.vertex_slide_along_normal = along_normal;
        if along_normal {
            params.edge_slide_distance = true;
            params.shift += amount;
        } else {
            params.edge_slide_distance = false;
            add_vertex_slide_amount(&mut params, amount, length.max(f64::MIN_POSITIVE));
        }
        self.publish_handle_params(Tool::VertexSlide, params);
    }
}

/// Add a world drag `amount` along an edge of `length` to Vertex Slide's
/// Percent (±100 % with Loop Slide on; Stop Negative Slide keeps it at 0
/// or more).
pub(crate) fn add_vertex_slide_amount(params: &mut Parameters, amount: f64, length: f64) {
    params.shift += amount / length;
    if params.slide_extras.loop_slide {
        params.shift = params.shift.clamp(-1., 1.);
    }
    if params.slide_extras.stop_negative {
        params.shift = params.shift.max(0.);
    }
}
