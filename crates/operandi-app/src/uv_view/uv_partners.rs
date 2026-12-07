//! UVT-343 (provisional, UVT-Q32): draw the picked copy in the selection
//! colour and its other UV positions in the seam partner colour.
use super::{UvGeometry, uv_positions_match};
use glam::DVec2;
use operandi_core::click_select::ClickHow;
use operandi_core::{Component, Mode, Selection, SharedList};
use std::collections::BTreeMap;
use std::rc::Rc;

type Edge = (u32, u32);
type Segment = (DVec2, DVec2);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum PickKey {
    Point(u32),
    Edge(Edge),
}

impl PickKey {
    fn from_hit(hit: Component) -> Option<Self> {
        match hit {
            Component::Vertex(point) => Some(Self::Point(point)),
            Component::Edge(a, b) => Some(Self::Edge((a.min(b), a.max(b)))),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct PickRevision(Rc<()>);

impl PartialEq for PickRevision {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// The mesh selection stores component IDs. Keep a UV view's picked faces
/// alongside that selection so a transform can move the UVs without losing
/// the picked side. Without a UV pick, every copy uses the selection colour.
#[derive(Debug, Default)]
pub(super) struct PickSides {
    map: String,
    selection: Selection,
    faces: BTreeMap<PickKey, u32>,
    revision: PickRevision,
}

impl PickSides {
    fn matches(&self, map: &str, sel: &Selection) -> bool {
        self.map == map
            && self.selection.item == sel.item
            && self.selection.mode == sel.mode
            && match sel.mode {
                Mode::Vertex => SharedList::same(&self.selection.vertices, &sel.vertices),
                Mode::Edge => SharedList::same(&self.selection.edges, &sel.edges),
                _ => false,
            }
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
            if let Some(key) = PickKey::from_hit(hit) {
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

    fn face(&self, key: PickKey) -> Option<u32> {
        self.faces.get(&key).copied()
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

    fn picked_copy(&self, picks: Option<&PickSides>, key: PickKey) -> Option<UvMark> {
        let face = picks?.face(key)?;
        let k = self.polygons.binary_search_by_key(&face, |p| p.0).ok()?;
        let (_, vertices, uv) = &self.polygons[k];
        match key {
            PickKey::Point(point) => {
                let i = vertices.iter().position(|&p| p == point)?;
                Some(UvMark::Point(uv[i]))
            }
            PickKey::Edge((a, b)) => {
                let i = vertices.iter().position(|&p| p == a)?;
                let next = (i + 1) % vertices.len();
                let prev = (i + vertices.len() - 1) % vertices.len();
                let j = [next, prev].into_iter().find(|&j| vertices[j] == b)?;
                Some(UvMark::Edge((uv[i], uv[j])))
            }
        }
    }
}

fn same_copy(a: UvMark, b: UvMark) -> bool {
    match (a, b) {
        (UvMark::Point(a), UvMark::Point(b)) => uv_positions_match(a, b),
        (UvMark::Edge((a, b)), UvMark::Edge((c, d))) => {
            uv_positions_match(a, c) && uv_positions_match(b, d)
        }
        _ => false,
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
    let mut mark_copies = |key, copies: &mut dyn Iterator<Item = UvMark>| {
        let primary = geometry.picked_copy(picks, key);
        for copy in copies {
            draw(copy, primary.is_some_and(|picked| !same_copy(copy, picked)));
        }
    };
    match sel.mode {
        Mode::Vertex => {
            for &point in &sel.vertices {
                let mut copies = points_for(points, point)
                    .iter()
                    .map(|&(_, uv)| UvMark::Point(uv));
                mark_copies(PickKey::Point(point), &mut copies);
            }
        }
        Mode::Edge => {
            for &(a, b) in &sel.edges {
                let edge = (a.min(b), a.max(b));
                let mut copies = geometry.edge_copies(edge).iter().copied().map(UvMark::Edge);
                mark_copies(PickKey::Edge(edge), &mut copies);
            }
        }
        _ => {}
    }
}
