// SPDX-License-Identifier: MIT
//! Reading a mesh.
use crate::edit::Edit;
use crate::numbers::{Plain, rows_of};
use operandi_kit_api::mesh_packet::{MAIN, Packet, Stream, domain, face_kind, flag, stream};

/// What a map has a value for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Domain {
    Point,
    /// One polygon's use of a point. Corners are numbered through all the
    /// polygons, in the order of [`Mesh::corners`].
    Corner,
}

impl Domain {
    pub(crate) fn code(self) -> u32 {
        match self {
            Self::Point => domain::POINT,
            Self::Corner => domain::CORNER,
        }
    }
}

/// What is selected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Selection<'a> {
    /// Nothing. A tool then works on the whole mesh.
    Nothing,
    Points(&'a [u32]),
    /// Each edge as its two points.
    Edges(&'a [[u32; 2]]),
    Polygons(&'a [u32]),
}

/// A vertex map: up to one value of `N` numbers per point or corner.
#[derive(Clone, Copy, Debug)]
pub struct Map<'a, const N: usize> {
    pub name: &'a str,
    pub domain: Domain,
    /// A morph map that holds positions instead of offsets.
    pub absolute: bool,
    /// A color map whose alpha is a value of its own.
    pub has_alpha: bool,
    /// The selected UV map.
    pub current: bool,
    rows: &'a [[f64; N]],
    present: Option<&'a [u8]>,
}

impl<const N: usize> Map<'_, N> {
    /// The value at a point or corner, or `None` when it has none there.
    pub fn get(&self, row: usize) -> Option<[f64; N]> {
        let there = self.present.is_none_or(|present| present[row] != 0);
        there.then(|| self.rows[row])
    }

    /// Every row's value in order, ready to change and hand to
    /// [`Edit::set_uv_map`] and its siblings.
    pub fn to_vec(&self) -> Vec<Option<[f64; N]>> {
        (0..self.rows.len()).map(|row| self.get(row)).collect()
    }
}

/// A mesh from before the tool or step. The arrays it gives lie in memory
/// Operandi lends for the call, so nothing is copied.
#[derive(Clone, Copy)]
pub struct Mesh<'a> {
    pub(crate) packet: &'a Packet<'a>,
    pub(crate) bytes: &'a [u8],
    /// [`MAIN`], or a linked item's number.
    pub(crate) index: u32,
}

impl<'a> Mesh<'a> {
    /// The mesh as it is, to change and give back.
    pub fn edit(&self) -> Edit {
        Edit::of(self)
    }

    /// Point positions `[x, y, z]` in meters, in the item's own space.
    pub fn points(&self) -> &'a [[f64; 3]] {
        self.stream(stream::POSITIONS).unwrap_or_default()
    }

    pub fn polygon_count(&self) -> usize {
        self.offsets().len().saturating_sub(1)
    }

    /// The points of one polygon, in order.
    pub fn polygon(&self, polygon: usize) -> &'a [u32] {
        let offsets = self.offsets();
        &self.corners()[offsets[polygon] as usize..offsets[polygon + 1] as usize]
    }

    /// Every polygon's points, in order.
    pub fn polygons(&self) -> impl ExactSizeIterator<Item = &'a [u32]> + use<'a> {
        let mesh = *self;
        (0..mesh.polygon_count()).map(move |polygon| mesh.polygon(polygon))
    }

    /// Where each polygon's corners start in [`Mesh::corners`], and the end.
    pub fn offsets(&self) -> &'a [u32] {
        self.column(stream::FACE_OFFSETS).unwrap_or_default()
    }

    /// The point of every corner, polygon after polygon.
    pub fn corners(&self) -> &'a [u32] {
        self.column(stream::CORNER_POINTS).unwrap_or_default()
    }

    /// A polygon's kind, from [`face_kind`].
    pub fn kind(&self, polygon: usize) -> u8 {
        let kinds = self.column::<u8>(stream::FACE_KIND);
        kinds.map_or(face_kind::FACE, |kinds| kinds[polygon])
    }

    /// Whether a polygon is a surface, not a line or a curve.
    pub fn is_surface(&self, polygon: usize) -> bool {
        self.kind(polygon) < face_kind::LINE
    }

    /// Each polygon's material as a name's number ([`Mesh::name`]).
    pub fn materials(&self) -> &'a [u32] {
        self.column(stream::FACE_MATERIAL).unwrap_or_default()
    }

    /// Each polygon's part as a name's number, or [`NONE`](crate::NONE).
    pub fn parts(&self) -> &'a [u32] {
        self.column(stream::FACE_PART).unwrap_or_default()
    }

    /// The name with this number.
    pub fn name(&self, number: u32) -> Option<&'a str> {
        self.packet.string(number)
    }

    /// What is selected on this mesh.
    pub fn selection(&self) -> Selection<'a> {
        let Some(entry) = self.packet.find(self.index, stream::SELECTED) else {
            return Selection::Nothing;
        };
        let single = || rows_of::<u32, 1>(self.bytes, entry).map(<[_]>::as_flattened);
        match entry.domain {
            domain::POINT => single().map(Selection::Points),
            domain::POLYGON => single().map(Selection::Polygons),
            domain::EDGE => rows_of(self.bytes, entry).map(Selection::Edges),
            _ => None,
        }
        .unwrap_or(Selection::Nothing)
    }

    /// The polygons to work on: the selected ones, or all of them when
    /// nothing is selected. None when points or edges are selected, which a
    /// tool with `takes = "polygons"` never sees.
    pub fn chosen_polygons(&self) -> Vec<u32> {
        match self.selection() {
            Selection::Nothing => (0..self.polygon_count() as u32).collect(),
            Selection::Polygons(polygons) => polygons.to_vec(),
            Selection::Points(_) | Selection::Edges(_) => Vec::new(),
        }
    }

    /// The points to work on, each once, lowest first: the selected ones,
    /// those of the selected edges or polygons, or all of them when nothing
    /// is selected.
    pub fn chosen_points(&self) -> Vec<u32> {
        let mut chosen = vec![false; self.points().len()];
        let mut choose = |points: &[u32]| {
            for &point in points {
                chosen[point as usize] = true;
            }
        };
        match self.selection() {
            Selection::Nothing => chosen.fill(true),
            Selection::Points(points) => choose(points),
            Selection::Edges(edges) => choose(edges.as_flattened()),
            Selection::Polygons(polygons) => {
                for &polygon in polygons {
                    choose(self.polygon(polygon as usize));
                }
            }
        }
        (0..)
            .zip(chosen)
            .filter_map(|(p, c)| c.then_some(p))
            .collect()
    }

    /// The falloff at a point: 0 for no effect, 1 for the whole effect, and
    /// 1 everywhere without a falloff. Operandi doesn't apply it for you.
    pub fn falloff(&self, point: u32) -> f64 {
        let weights = self.column::<f64>(stream::FALLOFF);
        weights.map_or(1.0, |weights| weights[point as usize])
    }

    /// For a tool with the `"symmetry"` layer while **Symmetry** is on: each
    /// point's partner on the other side, or [`NONE`](crate::NONE).
    pub fn mirror_points(&self) -> Option<&'a [u32]> {
        self.column(stream::MIRROR_POINTS)
    }

    /// The UV maps, `[u, v]` per corner or point.
    pub fn uv_maps(&self) -> Vec<Map<'a, 2>> {
        self.maps(stream::MAP_UV)
    }

    pub fn weight_maps(&self) -> Vec<Map<'a, 1>> {
        self.maps(stream::MAP_WEIGHT)
    }

    /// The color maps, `[r, g, b, a]`.
    pub fn color_maps(&self) -> Vec<Map<'a, 4>> {
        self.maps(stream::MAP_COLOR)
    }

    /// The morph maps, `[x, y, z]` per point: an offset, or a position when
    /// [`Map::absolute`] is set.
    pub fn morph_maps(&self) -> Vec<Map<'a, 3>> {
        self.maps(stream::MAP_MORPH)
    }

    /// Each edge that has an edge weight, as its two points and the weight.
    pub fn edge_weights(&self) -> impl Iterator<Item = ([u32; 2], f64)> + use<'a> {
        let edges: &[[u32; 2]] = self.stream(stream::CREASE_EDGES).unwrap_or_default();
        let weights: &[f64] = self.column(stream::CREASE_WEIGHTS).unwrap_or_default();
        edges.iter().copied().zip(weights.iter().copied())
    }

    /// The first array of `kind` (from [`stream`]) as rows of `N` numbers,
    /// for what the functions above don't cover. `None` when the mesh has
    /// none, or its numbers are of another type or width.
    pub fn stream<T: Plain, const N: usize>(&self, kind: u32) -> Option<&'a [[T; N]]> {
        rows_of(self.bytes, self.packet.find(self.index, kind)?)
    }

    fn column<T: Plain>(&self, kind: u32) -> Option<&'a [T]> {
        Some(self.stream::<T, 1>(kind)?.as_flattened())
    }

    fn maps<const N: usize>(&self, kind: u32) -> Vec<Map<'a, N>> {
        let own = |s: &&Stream| s.mesh == self.index && s.kind == kind;
        let map = |entry: &'a Stream| {
            let start = entry.presence as usize;
            Some(Map {
                name: self.packet.name(entry),
                domain: match entry.domain {
                    domain::POINT => Domain::Point,
                    domain::CORNER => Domain::Corner,
                    _ => return None,
                },
                absolute: entry.flags & flag::ABSOLUTE != 0,
                has_alpha: entry.flags & flag::RGBA != 0,
                current: entry.flags & flag::CURRENT != 0,
                rows: rows_of(self.bytes, entry)?,
                present: (start != 0).then(|| &self.bytes[start..][..entry.rows as usize]),
            })
        };
        self.packet
            .streams
            .iter()
            .filter(own)
            .filter_map(map)
            .collect()
    }

    pub(crate) fn is_main(&self) -> bool {
        self.index == MAIN
    }
}
