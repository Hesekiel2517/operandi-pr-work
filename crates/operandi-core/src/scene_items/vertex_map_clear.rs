//! Clear on a vertex map (`operandi.statistics.clear`, the Vertex Maps and
//! Statistics lists): takes the values off what is selected and leaves the
//! map in the list (rules CUM-01..11, MRF-31).
//!
//! - CUM-01/03 Only what the current mode's selection covers. Nothing
//!   selected, or a mode that selects no points, edges or polygons: the
//!   whole map.
//! - CUM-02 A cleared point or corner has no value; it isn't set to 0.
//! - CUM-04 Point values: the selected points, an edge's two ends, every
//!   point of a polygon.
//! - CUM-05..07 Corner values (UVs, a polygon's own colours and weights):
//!   with points, every corner at them; with edges, the two corners of the
//!   polygons that have the edge; with polygons, their own corners. A
//!   colour stored on a point stays on the polygons that aren't cleared, as
//!   their own.
//! - CUM-08 With a selection on one active mesh, a mesh with none keeps
//!   everything.
//! - CUM-09 With nothing selected, a point whose polygons are all hidden
//!   keeps its value, and so do its corners.
//!
//! One difference on purpose: for connected UVs the reference also clears
//! the neighbours' corners at shared points (CUM-06, 07). Ours never does,
//! as for split UVs and colours.
use crate::statistics::{MapKind, Row, target_meshes};
use crate::weight_map_edit::selected_points;
use crate::{Editor, Item, Mesh, Mode, Protection, Result, Scene};
use std::collections::{BTreeMap, HashSet};

type Corners<V> = Vec<Vec<Option<V>>>;

/// Which corners of a mesh go.
enum CornerScope {
    /// Every corner at a cleared point.
    AtPoints,
    /// The corners at the ends of these edges (lower point first), on the
    /// polygons that have them.
    Edges(HashSet<(u32, u32)>),
    Polygons(HashSet<u32>),
}

/// What Clear covers on one mesh.
struct Scope {
    /// Per point: its value goes.
    points: Vec<bool>,
    corners: CornerScope,
}

fn ordered(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

impl Scope {
    /// CUM-03, CUM-09: the whole mesh but what is hidden.
    fn whole(item: &Item) -> Self {
        let count = item.mesh.vertices.len();
        let mut points = vec![true; count];
        if let Some(p) = Protection::of(&item.mesh, &item.elements) {
            let mut used = vec![false; count];
            let mut shown = vec![false; count];
            for (face, hidden) in item.mesh.faces.iter().zip(&p.face_hidden) {
                for &v in &face.vertices {
                    used[v as usize] = true;
                    shown[v as usize] |= !hidden;
                }
            }
            for (v, clears) in points.iter_mut().enumerate() {
                *clears = shown[v] || !used[v];
            }
        }
        Self {
            points,
            corners: CornerScope::AtPoints,
        }
    }

    /// The current mode's selection on `item`; `None` when it has none.
    fn selected(scene: &Scene, item: &Item) -> Option<Self> {
        let covered = selected_points(scene, item.id);
        if covered.is_empty() {
            return None;
        }
        let mut points = vec![false; item.mesh.vertices.len()];
        for v in covered {
            if let Some(p) = points.get_mut(v as usize) {
                *p = true;
            }
        }
        let s = &scene.selection;
        let corners = match s.mode {
            Mode::Edge => {
                let edges = s.edges_of(item.id).iter();
                CornerScope::Edges(edges.map(|&(a, b)| ordered(a, b)).collect())
            }
            Mode::Polygon => CornerScope::Polygons(s.faces_of(item.id).iter().copied().collect()),
            _ => CornerScope::AtPoints,
        };
        Some(Self { points, corners })
    }

    /// Whether corner `c` of polygon `f`, whose points are `ring`, goes.
    fn corner(&self, f: usize, ring: &[u32], c: usize) -> bool {
        let v = ring[c];
        match &self.corners {
            CornerScope::AtPoints => self.points[v as usize],
            CornerScope::Polygons(faces) => faces.contains(&(f as u32)),
            CornerScope::Edges(edges) => {
                let next = ring[(c + 1) % ring.len()];
                let before = ring[(c + ring.len() - 1) % ring.len()];
                edges.contains(&ordered(v, next)) || edges.contains(&ordered(before, v))
            }
        }
    }

    fn clear_points<V>(&self, map: Option<&mut BTreeMap<u32, V>>) {
        if let Some(map) = map {
            map.retain(|&v, _| !self.points.get(v as usize).is_some_and(|&p| p));
        }
    }

    fn clear_corners<V>(&self, faces: &[crate::Face], rows: Option<&mut Corners<V>>) {
        for (f, (face, row)) in faces.iter().zip(rows.into_iter().flatten()).enumerate() {
            for (c, value) in row.iter_mut().enumerate().take(face.vertices.len()) {
                if value.is_some() && self.corner(f, &face.vertices, c) {
                    *value = None;
                }
            }
        }
    }

    /// CUM-06: a point's colour is about to go; the polygons round it that
    /// keep theirs take it over as their own.
    fn keep_on_neighbours<V: Clone>(
        &self,
        faces: &[crate::Face],
        points: &BTreeMap<u32, V>,
        rows: &mut Option<Corners<V>>,
    ) {
        if matches!(self.corners, CornerScope::AtPoints) {
            return;
        }
        for (f, face) in faces.iter().enumerate() {
            for (c, &v) in face.vertices.iter().enumerate() {
                if !self.points[v as usize] || self.corner(f, &face.vertices, c) {
                    continue;
                }
                let Some(value) = points.get(&v) else {
                    continue;
                };
                let rows = rows.get_or_insert_with(|| {
                    let row = |f: &crate::Face| vec![None; f.vertices.len()];
                    faces.iter().map(row).collect()
                });
                if let Some(corner) = rows.get_mut(f).and_then(|r| r.get_mut(c))
                    && corner.is_none()
                {
                    *corner = Some(value.clone());
                }
            }
        }
    }
}

/// Clears `row`'s map on every counted mesh, as one undo step.
pub fn clear_map(e: &mut Editor, row: &Row) -> Result<()> {
    e.require_idle()?;
    let Row::VertexMap(kind, name) = row else {
        return Err("Clear works on vertex maps".into());
    };
    let scopes: Vec<(u64, Option<Scope>)> = target_meshes(&e.scene)
        .into_iter()
        .filter_map(|id| e.scene.item(id))
        .map(|item| (item.id, Scope::selected(&e.scene, item)))
        .collect();
    let any_selected = scopes.iter().any(|(_, scope)| scope.is_some());
    let before = e.scene.clone();
    for (id, scope) in scopes {
        let Some(item) = e.scene.item_mut(id) else {
            continue;
        };
        let scope = match scope {
            Some(scope) => scope,
            None if any_selected => continue,
            None => Scope::whole(item),
        };
        if let Err(err) = clear_values(&mut item.mesh, *kind, name, &scope) {
            e.scene = before;
            return Err(err);
        }
    }
    crate::statistics_edit::finish(e, before, format!("Clear {row} (Statistics)"))
}

/// Takes `scope`'s values out of map `name`; the map stays.
fn clear_values(m: &mut Mesh, kind: MapKind, name: &str, scope: &Scope) -> Result<()> {
    let a = &mut *m.attributes;
    match kind {
        MapKind::Weight => {
            scope.clear_points(a.point_weights.get_mut(name));
            scope.clear_corners(&m.faces, a.corner_weights.get_mut(name));
        }
        MapKind::Color => {
            if let Some(points) = a.point_colors.get_mut(name) {
                let mut rows = a.corner_colors.remove(name);
                scope.keep_on_neighbours(&m.faces, points, &mut rows);
                if let Some(rows) = rows {
                    a.corner_colors.insert(name.to_owned(), rows);
                }
                scope.clear_points(Some(points));
            }
            scope.clear_corners(&m.faces, a.corner_colors.get_mut(name));
        }
        MapKind::Uv => {
            let rows = m.uv_maps.get_mut(name);
            scope.clear_corners(&m.faces, rows);
            // The shared value of a point; corners that stay hold their own.
            scope.clear_points(a.point_uvs.get_mut(name));
            if let Some(rows) = m.uv_maps.get(name)
                && a.uv_records.contains_key(name)
            {
                let records = crate::corner_uv::records_from_uvs(&m.faces, rows);
                a.uv_records.insert(name.to_owned(), records);
            }
        }
        MapKind::Morph => scope.clear_points(a.relative_morphs.get_mut(name)),
        MapKind::Normal | MapKind::Other => {
            return Err("Clear works on weight, UV, morph and colour maps".into());
        }
    }
    if let Some(typed) = a.typed_maps.get_mut(name)
        && MapKind::of_typed(&typed.kind) == kind
    {
        scope.clear_points(Some(&mut typed.points));
        scope.clear_corners(&m.faces, Some(&mut typed.corners));
    }
    Ok(())
}
