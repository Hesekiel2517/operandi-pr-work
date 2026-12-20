//! NG-212h on the rig: unfolding a Mesh Stack pushes the nodes its frame
//! would cover across the flow past it (down when the flow runs right,
//! right when it runs down), keeping the safe zone, in the same undo step
//! as the unfold; folding it puts back every node the unfolding moved,
//! unless the user moved it since.
//!
//! *Provisional*: what was pushed is remembered for the session only
//! (after a reopen, folding leaves the nodes where they are), and the
//! stack's inside and the nodes wired to it aren't re-arranged yet.

use super::schematic_canvas::RigModel;
use super::schematic_select::{FOLD_BEGIN, FOLD_END};
use super::schematic_ui::place_arg;
use super::stack_frames::{in_frame, item_of};
use crate::*;
use eframe::egui::Rect;
use operandi_core::rigging::schematic_pages::PageId;

/// One edge of a rect, across the flow.
type Edge = fn(&Rect) -> f32;

/// One node the unfolding moved: its key, where it was, where it went.
pub(crate) type Pushed = (String, [f32; 2], [f32; 2]);

/// The nodes a frame at `frame` pushes away: those it covers (with the
/// safe zone round it), and every node past them in the frame's span, so
/// they keep their arrangement. `boxes` are the page's movable nodes:
/// key, page rect, saved corner.
pub(super) fn push_moves(
    frame: Rect,
    boxes: &[(String, Rect, [f32; 2])],
    safe: f32,
    vertical: bool,
) -> Vec<Pushed> {
    let zone = frame.expand(safe);
    // Across the flow: y when it runs right, x when it runs down.
    let (lo, hi): (Edge, Edge) = if vertical {
        (|r| r.left(), |r| r.right())
    } else {
        (|r| r.top(), |r| r.bottom())
    };
    let start = boxes
        .iter()
        .filter(|(_, r, _)| r.intersects(zone))
        .map(|(_, r, _)| lo(r))
        .fold(f32::INFINITY, f32::min);
    if !start.is_finite() {
        return vec![];
    }
    let d = hi(&frame) + safe - start;
    if d <= 0. {
        return vec![];
    }
    let in_span = |r: &Rect| {
        if vertical {
            r.bottom() > zone.top() && r.top() < zone.bottom()
        } else {
            r.right() > zone.left() && r.left() < zone.right()
        }
    };
    boxes
        .iter()
        .filter(|(_, r, _)| lo(r) >= start - 0.5 && in_span(r))
        .map(|(k, _, p)| {
            let to = if vertical {
                [p[0] + d, p[1]]
            } else {
                [p[0], p[1] + d]
            };
            (k.clone(), *p, to)
        })
        .collect()
}

/// Where the pushed nodes go back to: those still where the unfolding
/// put them.
pub(super) fn restore_moves(
    pushed: &[Pushed],
    at: &std::collections::BTreeMap<String, [f32; 2]>,
) -> Vec<(String, [f32; 2])> {
    pushed
        .iter()
        .filter(|(k, _, to)| {
            at.get(k)
                .is_some_and(|p| (p[0] - to[0]).abs() < 0.5 && (p[1] - to[1]).abs() < 0.5)
        })
        .map(|(k, from, _)| (k.clone(), *from))
        .collect()
}

impl Operandi {
    /// The lines of a click on a ▸ / ▾ mark (NG-465, NG-212h): the
    /// unfold toggle, with the nodes it pushes away or puts back, as one
    /// undo step.
    pub(super) fn stack_unfold_lines(
        &mut self,
        ws: u64,
        key: &str,
        built: &RigModel,
    ) -> Vec<String> {
        let toggle = format!("operandi.graph.unfold workspace:{ws} nodes:{key}");
        let Some(item) = item_of(key) else {
            return vec![toggle];
        };
        let view = self.schematic_page(PageId::Saved(ws));
        let folding = self.schematic.unfolded.contains(key);
        let places: Vec<(String, [f32; 2])> = if folding {
            let pushed = self.schematic.pushed.remove(&item).unwrap_or_default();
            restore_moves(&pushed, &view.positions)
        } else {
            let Some(frame) = self.schematic.would_open.get(&item).copied() else {
                return vec![toggle];
            };
            let boxes: Vec<(String, Rect, [f32; 2])> = built
                .model
                .boxes
                .iter()
                .filter(|b| !b.hidden && b.id.0 != key && !in_frame(&b.id.0))
                .filter_map(|b| {
                    let at = view.positions.get(&b.id.0)?;
                    Some((b.id.0.clone(), b.page_rect(), *at))
                })
                .collect();
            let safe = f32::from(self.ui_preferences.arrange_safe_zone);
            let moves = push_moves(frame, &boxes, safe, self.ui_preferences.rig_vertical);
            let places = moves.iter().map(|(k, _, to)| (k.clone(), *to)).collect();
            self.schematic.pushed.insert(item, moves);
            places
        };
        if places.is_empty() {
            return vec![toggle];
        }
        vec![
            format!(
                "{FOLD_BEGIN}{}",
                if folding {
                    "Fold Mesh Stack"
                } else {
                    "Unfold Mesh Stack"
                }
            ),
            toggle,
            format!(
                "operandi.rig.schematicPlace workspace:{ws} place:{}",
                place_arg(places.iter().map(|(k, p)| (k, p)))
            ),
            FOLD_END.to_owned(),
        ]
    }
}
