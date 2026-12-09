//! The UV map list's Paste follows the selection (#750; spec
//! uv-component-pick-copy UVM-01..07). Copy always takes the whole map;
//! what Paste writes depends on the components selected when it runs:
//!
//! - nothing: every value in the clipboard;
//! - polygons: each selected polygon's corners;
//! - points: every value of those points, shared and seam copies alike;
//! - edges: every value of both end points.
//!
//! A point's shared value (the one every corner without its own value
//! uses) belongs to the point, so when a selected polygon writes it, the
//! unselected corners that used the target's old shared value follow
//! (UVM-03). Values the clipboard lacks leave the target alone (UVM-05),
//! and polygons the target hasn't mapped get mapped (UVM-04).
//!
//! Provisional (UVM-Q01): values match by point and polygon number, so
//! Paste needs the same polygons as the copied mesh (UVE-1 Q3).
use super::corner_uv::{UvRows, continuous_uv, is_continuous, records_from_uvs};
use crate::{Mesh, Mode, Selection};
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet};

/// What a Paste writes (UVM-02).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum PasteScope {
    /// Nothing selected: the whole clipboard.
    #[default]
    Whole,
    /// Polygon mode: these polygons' corners.
    Polygons(BTreeSet<usize>),
    /// Point or edge mode: every corner of these points.
    Points(BTreeSet<u32>),
}

impl PasteScope {
    /// The scope of `selection` on `mesh` (the selection's item). An empty
    /// selection, or Item mode, pastes the whole map.
    pub fn of(selection: &Selection, mesh: &Mesh) -> Self {
        match selection.mode {
            Mode::Polygon => {
                let faces: BTreeSet<usize> = selection
                    .faces
                    .iter()
                    .map(|&f| f as usize)
                    .filter(|&f| f < mesh.faces.len())
                    .collect();
                if faces.is_empty() {
                    Self::Whole
                } else {
                    Self::Polygons(faces)
                }
            }
            Mode::Vertex | Mode::Edge => {
                let points: BTreeSet<u32> = selection
                    .points(mesh)
                    .into_iter()
                    .filter(|&v| (v as usize) < mesh.vertices.len())
                    .collect();
                if points.is_empty() {
                    Self::Whole
                } else {
                    Self::Points(points)
                }
            }
            Mode::Item | Mode::Center | Mode::Pivot => Self::Whole,
        }
    }
}

/// The copied map: its corner values and its stored shared values.
pub(crate) struct Source<'a> {
    pub rows: &'a UvRows,
    pub points: Option<&'a BTreeMap<u32, DVec2>>,
}

/// Every point's corners, as (polygon, corner) pairs.
fn corners_by_point(mesh: &Mesh) -> Vec<Vec<(usize, usize)>> {
    let mut out = vec![Vec::new(); mesh.vertices.len()];
    for (f, face) in mesh.faces.iter().enumerate() {
        for (i, &v) in face.vertices.iter().enumerate() {
            if let Some(list) = out.get_mut(v as usize) {
                list.push((f, i));
            }
        }
    }
    out
}

/// A map's shared value of point `v` (`continuous_uv`).
fn shared(
    rows: &UvRows,
    points: Option<&BTreeMap<u32, DVec2>>,
    corners: &[(usize, usize)],
    v: u32,
) -> Option<DVec2> {
    continuous_uv(points, v, corners.iter().map(|&(f, i)| (f, rows[f][i])))
}

/// Paste `src` into map `name` of `mesh` within `scope`. The caller has
/// checked that the map exists and that `src` fits the mesh's polygons.
pub(crate) fn paste(mesh: &mut Mesh, name: &str, src: &Source, scope: &PasteScope) {
    let corners = corners_by_point(mesh);
    let before = mesh.uv_maps[name].clone();
    let mut rows = before.clone();
    // The points whose shared value the paste sets, and that value.
    let mut new_shared = BTreeMap::<u32, DVec2>::new();
    let write_point = |v: u32, rows: &mut UvRows, new_shared: &mut BTreeMap<u32, DVec2>| {
        let around = &corners[v as usize];
        for &(f, i) in around {
            if let Some(uv) = src.rows[f][i] {
                rows[f][i] = Some(uv);
            }
        }
        if let Some(uv) = shared(src.rows, src.points, around, v) {
            new_shared.insert(v, uv);
        }
    };
    match scope {
        PasteScope::Whole => {
            for v in 0..mesh.vertices.len() as u32 {
                write_point(v, &mut rows, &mut new_shared);
            }
        }
        PasteScope::Points(points) => {
            for &v in points {
                write_point(v, &mut rows, &mut new_shared);
            }
        }
        PasteScope::Polygons(faces) => {
            for &f in faces {
                for (i, &v) in mesh.faces[f].vertices.iter().enumerate() {
                    let Some(uv) = src.rows[f][i] else {
                        continue;
                    };
                    rows[f][i] = Some(uv);
                    let around = &corners[v as usize];
                    if is_continuous(Some(uv), shared(src.rows, src.points, around, v)) {
                        new_shared.insert(v, uv);
                    }
                }
            }
            let target_points = mesh.attributes.point_uvs.get(name);
            for (&v, &uv) in &new_shared {
                let around = &corners[v as usize];
                // UVM-03: unselected corners on the target's old shared
                // value move with it; seam copies and unmapped corners stay.
                let Some(old) = shared(&before, target_points, around, v) else {
                    continue;
                };
                for &(g, j) in around {
                    if !faces.contains(&g) && is_continuous(before[g][j], Some(old)) {
                        rows[g][j] = Some(uv);
                    }
                }
            }
        }
    }
    store(mesh, name, rows, src.points.is_some(), new_shared);
}

/// Write the pasted rows and keep the map's companions in step: stored
/// shared values for the points the paste set (when either map keeps
/// them) and rebuilt corner records.
fn store(
    mesh: &mut Mesh,
    name: &str,
    rows: UvRows,
    source_keeps_points: bool,
    new_shared: BTreeMap<u32, DVec2>,
) {
    let at = &mut mesh.attributes;
    if source_keeps_points || at.point_uvs.contains_key(name) {
        at.point_uvs
            .entry(name.to_owned())
            .or_default()
            .extend(new_shared);
    }
    if at.uv_records.contains_key(name) {
        at.uv_records
            .insert(name.to_owned(), records_from_uvs(&mesh.faces, &rows));
    }
    mesh.uv_maps.insert(name.to_owned(), rows);
}
