//! What a click on points or edges takes, adds (Shift) or removes (Ctrl),
//! and what lights up under the pointer before it (WFP-01..14, 40, 41, the
//! maintainer, 2026-12-26). In a
//! Wireframe view both reach the far side, as paint and lasso selection do
//! there (#2318). Clicks that don't reach through pick the one nearest
//! visible element. Still open: docs/questions/wireframe-clicks.md.
use super::*;
use crate::selection_preferences::PolygonSelection;

/// Edges this close to the nearest one's distance on screen count as lying
/// on top of it, and one click takes them all (WFP-05: "0.5 px or less").
pub(super) const SAME_EDGE_DISTANCE: f32 = 0.5;

impl Operandi {
    /// Whether a click picks points and edges on the far side: the view's
    /// style and the Polygon Selection preference decide (WFP-10). Shortest
    /// Path Mode runs a path between the last two picks, so there a click
    /// keeps to one visible element (WFP-Q07).
    pub(super) fn click_reaches_through(&self) -> bool {
        matches!(self.editor.scene.selection.mode, Mode::Vertex | Mode::Edge)
            && !self.selection_preferences.shortest_path_mode
            && self.far_side_in_reach()
    }

    /// Whether the view's style and the Polygon Selection preference let the
    /// pointer reach points and edges on the far side (WFP-10). Element Move
    /// follows it too.
    pub(super) fn far_side_in_reach(&self) -> bool {
        match self.selection_preferences.polygon_selection {
            PolygonSelection::FrontfaceAndWireframe | PolygonSelection::FrontfaceAndBackface => {
                self.wireframe_view()
            }
            PolygonSelection::NoRaycast => true,
            PolygonSelection::FrontfaceOnly | PolygonSelection::AlwaysRaycast => false,
        }
    }

    /// Everything a selecting click at `p` acts on, nearest first: a plain
    /// click takes it, Shift adds it, Ctrl removes it (WFP-40, 41).
    pub(super) fn click_hits(&self, p: Pos2, r: Rect) -> Vec<(u64, Component)> {
        if self.click_reaches_through() {
            self.hits_through(p, r)
        } else {
            self.pick_component(p, r).into_iter().collect()
        }
    }

    /// The points or edges that light up under the pointer: what a
    /// click acts on (WFP-14), or with Closest rollovers the nearest element.
    pub(super) fn rollover_hits(
        &self,
        p: Pos2,
        r: Rect,
        surface: &picking::Surface,
    ) -> Vec<(u64, Component)> {
        if self.click_reaches_through() && !self.closest_rollovers() {
            self.hits_through(p, r)
        } else {
            let hit = self.rollover_component_on(p, r, surface);
            hit.into_iter().collect()
        }
    }

    /// Every point within reach (WFP-03), or the edge nearest on screen
    /// with those on top of it (WFP-04..06). Nothing blocks, not even
    /// another mesh drawn solid (WFP-13).
    fn hits_through(&self, p: Pos2, r: Rect) -> Vec<(u64, Component)> {
        self.hits_through_among(p, &self.pick_candidates(p, p, r))
    }

    /// `hits_through` among `candidates`: a paint stroke gathers them once
    /// per move and asks at every spot along it (WFP-31).
    pub(super) fn hits_through_among(
        &self,
        p: Pos2,
        candidates: &PickCandidates,
    ) -> Vec<(u64, Component)> {
        let radius = self.pick_radius();
        let points = candidates
            .points
            .iter()
            .map(|&(id, v, q, _)| (q.distance(p), id, Component::Vertex(v)));
        let edges = candidates.edges.iter().map(|&(id, a, b, ends, _)| {
            let [(qa, _), (qb, _)] = ends;
            let distance = input::segment_distance(p, qa, qb);
            (distance, id, Component::Edge(a, b))
        });
        let mut hits: Vec<(f32, u64, Component)> =
            points.chain(edges).filter(|h| h.0 < radius).collect();
        hits.sort_by(|x, y| x.0.total_cmp(&y.0));
        if self.editor.scene.selection.mode == Mode::Edge {
            let nearest = hits.first().map_or(0., |h| h.0);
            hits.retain(|h| h.0 <= nearest + SAME_EDGE_DISTANCE);
        }
        // A smooth edge is several drawn pieces of one edge.
        let mut out: Vec<(u64, Component)> = Vec::with_capacity(hits.len());
        for (_, id, hit) in hits {
            if !out.contains(&(id, hit)) {
                out.push((id, hit));
            }
        }
        out
    }
}
