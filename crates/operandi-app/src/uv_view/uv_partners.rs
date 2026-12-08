//! UVT-343 (provisional, UVT-Q32): draw the picked copy in the selection
//! colour and its other UV positions in the seam partner colour.
use super::{UvGeometry, uv_positions_match};
use glam::DVec2;
use operandi_core::click_select::ClickHow;
use operandi_core::uv_copy_selection::Corner;
use operandi_core::{Component, Mode, Selection, SharedList};
use std::collections::BTreeMap;
use std::rc::Rc;

type Edge = (u32, u32);
type Segment = (DVec2, DVec2);

#[derive(Clone, Debug, Default)]
pub(super) struct PickRevision(Rc<()>);

impl PartialEq for PickRevision {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Edge selection stores mesh edge IDs. Remember the picked faces so an
/// edge's picked side survives a UV transform. Point copies live in Selection.
#[derive(Debug, Default)]
pub(super) struct PickSides {
    map: String,
    selection: Selection,
    faces: BTreeMap<Edge, u32>,
    revision: PickRevision,
}

impl PickSides {
    fn matches(&self, map: &str, sel: &Selection) -> bool {
        self.map == map
            && self.selection.item == sel.item
            && sel.mode == Mode::Edge
            && SharedList::same(&self.selection.edges, &sel.edges)
    }

    pub(super) fn active(&self, map: &str, sel: &Selection) -> Option<&Self> {
        (self.matches(map, sel) && !self.faces.is_empty()).then_some(self)
    }

    pub(super) fn revision(&self) -> PickRevision {
        self.revision.clone()
    }

    pub(super) fn record(
        &mut self,
        map: String,
        before: &Selection,
        after: &Selection,
        how: ClickHow,
        hits: impl IntoIterator<Item = (Component, u32)>,
    ) {
        if how == ClickHow::Replace || !self.matches(&map, before) {
            self.faces.clear();
        }
        for (hit, face) in hits {
            if let Component::Edge(a, b) = hit {
                let key = (a.min(b), a.max(b));
                if how == ClickHow::Remove {
                    self.faces.remove(&key);
                } else {
                    self.faces.insert(key, face);
                }
            }
        }
        self.map = map;
        self.selection = after.clone();
        self.revision = PickRevision::default();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum UvMark {
    Point(DVec2),
    Edge(Segment),
}

/// Sorted by mesh point. Shared by the point layer and selection lookups.
pub(super) fn point_copies(geometry: &UvGeometry) -> Vec<(u32, DVec2)> {
    let mut points: Vec<_> = geometry
        .polygons
        .iter()
        .flat_map(|(_, v, q)| v.iter().copied().zip(q.iter().copied()))
        .collect();
    points.sort_unstable_by(|(a, p), (b, q)| {
        a.cmp(b)
            .then_with(|| p.x.total_cmp(&q.x))
            .then_with(|| p.y.total_cmp(&q.y))
    });
    points.dedup_by(|(a, p), (b, q)| a == b && uv_positions_match(*p, *q));
    points
}

pub(super) fn points_for(points: &[(u32, DVec2)], point: u32) -> &[(u32, DVec2)] {
    let start = points.partition_point(|&(key, _)| key < point);
    let len = points[start..].partition_point(|&(key, _)| key == point);
    &points[start..start + len]
}

impl UvGeometry {
    fn edge_copies(&self, edge: Edge) -> &[Segment] {
        let Ok(k) = self
            .wire_starts
            .binary_search_by_key(&edge, |&(key, _)| key)
        else {
            return &[];
        };
        let start = self.wire_starts[k].1;
        let end = self.wire_starts.get(k + 1).map_or(self.wire.len(), |e| e.1);
        &self.wire[start..end]
    }

    fn polygon(&self, face: u32) -> Option<(&[u32], &[DVec2])> {
        let index = self.polygons.binary_search_by_key(&face, |p| p.0).ok()?;
        let (_, vertices, uv) = &self.polygons[index];
        Some((vertices, uv))
    }

    fn corner_position(&self, point: u32, (face, corner): Corner) -> Option<DVec2> {
        let (vertices, uv) = self.polygon(face)?;
        let corner = corner as usize;
        (vertices.get(corner) == Some(&point)).then(|| uv[corner])
    }

    fn edge_position(&self, (a, b): Edge, face: u32) -> Option<Segment> {
        let (vertices, uv) = self.polygon(face)?;
        let i = vertices.iter().position(|&p| p == a)?;
        let next = (i + 1) % vertices.len();
        let prev = (i + vertices.len() - 1) % vertices.len();
        let j = [next, prev].into_iter().find(|&j| vertices[j] == b)?;
        Some((uv[i], uv[j]))
    }
}

/// Emit the copies of selected components only. The bool marks a partner.
/// Both renderers share this classification (UIC-01).
pub(super) fn selection_marks(
    geometry: &UvGeometry,
    points: &[(u32, DVec2)],
    sel: &Selection,
    picks: Option<&PickSides>,
    mut draw: impl FnMut(UvMark, bool),
) {
    match sel.mode {
        Mode::Vertex => {
            let picks = sel.uv_copy_picks();
            for &point in &sel.vertices {
                let picked = picks.and_then(|picks| picks.get(&point));
                for &(_, copy) in points_for(points, point) {
                    // UVP-01/07: a dot is selected if a picked corner is drawn there.
                    // Whole-point selection has no corner restriction.
                    let partner = picked.is_some_and(|corners| {
                        !corners.iter().any(|&corner| {
                            geometry
                                .corner_position(point, corner)
                                .is_some_and(|uv| uv_positions_match(copy, uv))
                        })
                    });
                    draw(UvMark::Point(copy), partner);
                }
            }
        }
        Mode::Edge => {
            for &(a, b) in &sel.edges {
                let edge = (a.min(b), a.max(b));
                let picked = picks
                    .and_then(|picks| picks.faces.get(&edge))
                    .and_then(|&face| geometry.edge_position(edge, face));
                for &(a, b) in geometry.edge_copies(edge) {
                    let partner = picked.is_some_and(|(c, d)| {
                        !uv_positions_match(a, c) || !uv_positions_match(b, d)
                    });
                    draw(UvMark::Edge((a, b)), partner);
                }
            }
        }
        _ => {}
    }
}
