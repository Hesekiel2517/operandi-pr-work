//! UVT-132: Linear and Radial falloffs are placed and measured in U and V.
//! In a UV view their handles sit in UV and drag there: Linear's Start and
//! End, Radial's Center and its U and V Size handles (Size Z means nothing
//! on the flat map, UVT-135). The handles reuse the 3D views' moves
//! (`falloff_view::moved_falloff`), with the drag measured in UV units.
use super::*;
use crate::handle_ids::FalloffHandle;
use operandi_core::Falloff;

/// How close (screen points) a press must be to a falloff handle, as the
/// UV transform handles' `GRAB` plus the same slack their centre gets.
const FALLOFF_GRAB: f32 = GRAB + 2.;
/// Half the side of a Radial Size handle's box (screen points), as the
/// UV Scale handles' squares.
const SIZE_BOX_HALF: f32 = 4.5;

/// The handles of `field` in UV: where each sits, and what it moves.
pub(super) fn uv_falloff_handles(field: Falloff) -> Vec<(DVec2, FalloffHandle)> {
    match field {
        Falloff::Linear(f) => vec![
            (f.start.truncate(), FalloffHandle::Point(0)),
            (f.end.truncate(), FalloffHandle::Point(1)),
        ],
        Falloff::Radial(f) => {
            let c = f.center.truncate();
            vec![
                (c, FalloffHandle::Point(0)),
                (c + DVec2::new(f.size.x, 0.), FalloffHandle::Point(1)),
                (c + DVec2::new(0., f.size.y), FalloffHandle::Point(2)),
            ]
        }
        _ => Vec::new(),
    }
}

/// A falloff handle in a UV view: the layer of the stack it belongs to (0
/// the first), which handle it is, and that layer's falloff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct UvFalloffGrip {
    pub layer: usize,
    pub kind: FalloffHandle,
    pub start: Falloff,
}

impl Operandi {
    /// The falloff handle under `p` (screen) with the falloff as it is now,
    /// while a UV tool is on. Size handles win over the centre they may
    /// sit on when Size is 0, so a collapsed Radial can be opened again.
    pub(super) fn uv_falloff_hit(&self, r: Rect, uv: &UvView, p: Pos2) -> Option<UvFalloffGrip> {
        if !self.uv_tool_live() {
            return None;
        }
        let near: Vec<(f32, UvFalloffGrip)> = self
            .falloff_layers()
            .into_iter()
            .flat_map(|(layer, start)| {
                uv_falloff_handles(start)
                    .into_iter()
                    .rev()
                    .map(move |(at, kind)| (at, UvFalloffGrip { layer, kind, start }))
            })
            .map(|(at, grip)| (uv.to_screen(r, at).distance(p), grip))
            .filter(|(d, _)| *d <= FALLOFF_GRAB)
            .collect();
        // TWF-03: of two falloffs' overlapping handles, the first one added.
        let least = near.iter().map(|n| n.0).min_by(f32::total_cmp)?;
        near.into_iter()
            .find(|n| n.0 <= least + crate::viewport::falloff_view::OVERLAP)
            .map(|(_, grip)| grip)
    }

    /// Starts a falloff handle drag: one falloff undo step, as in 3D.
    pub(super) fn uv_begin_falloff_drag(&mut self, grip: UvFalloffGrip, from: Pos2) -> Drag {
        self.editor.begin_falloff_edit();
        self.hold_pointer();
        Drag::FalloffHandle { grip, from }
    }

    /// One frame of a falloff handle drag: the handle moves by the
    /// pointer's travel since the press, in U and V.
    pub(super) fn uv_falloff_drag(
        &mut self,
        r: Rect,
        uv: &UvView,
        grip: UvFalloffGrip,
        from: Pos2,
        p: Pos2,
    ) {
        let d = uv.to_uv(r, p) - uv.to_uv(r, from);
        let moved = crate::viewport::falloff_view::moved_falloff;
        let Some(next) = moved(grip.start, grip.kind, d.extend(0.)) else {
            return;
        };
        let now = self.falloff_layers().get(grip.layer).map(|l| l.1);
        if Some(next) != now && next.validate().is_ok() {
            self.replace_falloff_layer(grip.layer, next);
        }
    }

    /// The falloff's handles over its outline (`paint_uv_falloff`): round
    /// dots for Start, End and Center, boxes for Radial's Size handles,
    /// lit under the pointer or while dragged.
    pub(super) fn paint_uv_falloff_handles(&self, painter: &egui::Painter, r: Rect, uv: &UvView) {
        if !self.uv_tool_live() {
            return;
        }
        let hot = match &uv.drag {
            Some(Drag::FalloffHandle { grip, .. }) => Some((grip.layer, grip.kind)),
            _ => painter
                .ctx()
                .pointer_hover_pos()
                .filter(|p| r.contains(*p))
                .and_then(|p| self.uv_falloff_hit(r, uv, p))
                .map(|grip| (grip.layer, grip.kind)),
        };
        for (layer, field) in self.falloff_layers() {
            let radial = matches!(field, Falloff::Radial(_));
            for (at, kind) in uv_falloff_handles(field) {
                let q = uv.to_screen(r, at);
                let colour = if hot == Some((layer, kind)) {
                    theme::viewport::selection()
                } else {
                    theme::viewport::tweak_range()
                };
                if radial && kind != FalloffHandle::Point(0) {
                    let side = vec2(SIZE_BOX_HALF, SIZE_BOX_HALF) * 2.;
                    painter.rect_filled(Rect::from_center_size(q, side), 1., colour);
                } else {
                    painter.circle_filled(q, 4., colour);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_handles_sit_at_centre_and_u_v_sizes() {
        let f = operandi_core::RadialFalloff {
            center: glam::DVec3::new(0.25, 0.5, 0.),
            size: glam::DVec3::new(0.1, 0.2, 0.3),
            ..Default::default()
        };
        let points: Vec<_> = uv_falloff_handles(Falloff::Radial(f))
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(
            points,
            [
                DVec2::new(0.25, 0.5),
                DVec2::new(0.35, 0.5),
                DVec2::new(0.25, 0.7)
            ]
        );
    }
}
