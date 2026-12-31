// SPDX-License-Identifier: MIT
//! Changing a mesh and writing the result.
use crate::mesh::{Domain, Mesh};
use crate::numbers::{Plain, Rows};
use operandi_kit_api::mesh_packet::{
    ALIGN, ENTRY_BYTES, HEADER_BYTES, MAGIC, MAIN, MAJOR, MINOR, NONE, Number, domain, flag,
    is_kept_kind, stream,
};

/// Polygons for [`Edit::set_polygons`].
#[derive(Clone, Debug)]
pub struct Polygons {
    offsets: Vec<[u32; 1]>,
    corners: Vec<[u32; 1]>,
    from: Vec<[u32; 1]>,
}

impl Default for Polygons {
    fn default() -> Self {
        Self::new()
    }
}

impl Polygons {
    pub fn new() -> Self {
        Self {
            offsets: vec![[0]],
            corners: Vec::new(),
            from: Vec::new(),
        }
    }

    /// Adds a polygon with these points. `from` is the input polygon it was
    /// made from, whose material, part, UVs and so on it takes over, or
    /// `None` for one that has nothing to do with the input.
    pub fn push(&mut self, points: &[u32], from: Option<u32>) {
        self.corners.extend(points.iter().map(|&point| [point]));
        self.offsets.push([self.corners.len() as u32]);
        self.from.push([from.unwrap_or(NONE)]);
    }

    pub fn len(&self) -> usize {
        self.from.len()
    }

    pub fn is_empty(&self) -> bool {
        self.from.is_empty()
    }
}

/// One array of the result.
struct Entry {
    kind: u32,
    domain: u32,
    name: u32,
    flags: u32,
    /// `None`: it stays as the input has it.
    rows: Option<Box<dyn Rows>>,
    /// One byte per row, 1 where it has a value; `None` when all have.
    present: Option<Vec<u8>>,
}

/// What a tool gives back: the mesh it got ([`Mesh::edit`]) with its
/// changes. Everything it leaves alone stays as it was, and an edit without
/// a change leaves the mesh as it is.
pub struct Edit {
    basis: u64,
    names: Vec<String>,
    entries: Vec<Entry>,
    points: Vec<[f64; 3]>,
    /// The input point each point was, or [`NONE`]. Filled when that isn't
    /// simply its own number.
    points_from: Option<Vec<[u32; 1]>>,
    input_points: usize,
    points_changed: bool,
    polygons: Option<Polygons>,
    changed: bool,
}

impl Edit {
    pub(crate) fn of(mesh: &Mesh) -> Self {
        let packet = mesh.packet;
        let names = (0..).map_while(|i| packet.string(i)).map(str::to_owned);
        let kept = |s: &&_| -> bool {
            let s: &operandi_kit_api::mesh_packet::Stream = s;
            s.mesh == mesh.index && is_kept_kind(s.kind)
        };
        let mut edit = Self {
            basis: packet.basis,
            names: names.collect(),
            entries: Vec::new(),
            points: mesh.points().to_vec(),
            points_from: None,
            input_points: mesh.points().len(),
            points_changed: false,
            polygons: None,
            changed: false,
        };
        if mesh.is_main() {
            let keep = |s: &operandi_kit_api::mesh_packet::Stream| Entry {
                kind: s.kind,
                domain: s.domain,
                name: s.name,
                flags: flag::KEEP,
                rows: None,
                present: None,
            };
            edit.entries = packet.streams.iter().filter(kept).map(keep).collect();
        }
        edit
    }

    /// A mesh from nothing, for an item a tool makes. Add points and give it
    /// its polygons.
    pub fn new() -> Self {
        Self {
            basis: 0,
            names: Vec::new(),
            entries: Vec::new(),
            points: Vec::new(),
            points_from: None,
            input_points: 0,
            points_changed: true,
            polygons: Some(Polygons::new()),
            changed: true,
        }
    }

    /// The points of the result, to move them.
    pub fn points_mut(&mut self) -> &mut [[f64; 3]] {
        self.points_changed = true;
        &mut self.points
    }

    /// Adds a point and gives its number.
    pub fn add_point(&mut self, position: [f64; 3]) -> u32 {
        self.points_changed = true;
        let own = self.points.len();
        self.points_from
            .get_or_insert_with(|| (0..own as u32).map(|p| [p]).collect())
            .push([NONE]);
        self.points.push(position);
        own as u32
    }

    /// Replaces all the points: each one's position, and the input point it
    /// was or `None` for a new one, so that weights, morphs and selection
    /// sets can follow. Give the polygons for the new numbers too
    /// ([`Edit::set_polygons`]).
    pub fn set_points(&mut self, points: impl IntoIterator<Item = ([f64; 3], Option<u32>)>) {
        self.points_changed = true;
        let split = |(position, from): ([f64; 3], Option<u32>)| (position, [from.unwrap_or(NONE)]);
        let (points, from) = points.into_iter().map(split).unzip();
        self.points = points;
        self.points_from = Some(from);
    }

    /// Replaces all the polygons.
    pub fn set_polygons(&mut self, polygons: Polygons) {
        self.polygons = Some(polygons);
    }

    /// The number of a name, for [`Edit::set_materials`] and
    /// [`Edit::set_parts`]. The input's names keep the numbers they had.
    pub fn name(&mut self, name: &str) -> u32 {
        let found = self.names.iter().position(|own| own == name);
        found.unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        }) as u32
    }

    /// Each polygon's material, as a name's number ([`Edit::name`]).
    pub fn set_materials(&mut self, materials: Vec<u32>) {
        self.set_column(stream::FACE_MATERIAL, materials);
    }

    /// Each polygon's part, as a name's number or [`NONE`].
    pub fn set_parts(&mut self, parts: Vec<u32>) {
        self.set_column(stream::FACE_PART, parts);
    }

    /// Each polygon's kind, from [`face_kind`](crate::face_kind).
    pub fn set_kinds(&mut self, kinds: Vec<u8>) {
        self.set_column(stream::FACE_KIND, kinds);
    }

    /// Adds or replaces a UV map: a value per point or corner of the result,
    /// `None` where it has none.
    pub fn set_uv_map(&mut self, name: &str, domain: Domain, rows: Vec<Option<[f64; 2]>>) {
        // By point or by corner is the same UV map.
        self.remove_map(stream::MAP_UV, name);
        self.set_map(stream::MAP_UV, name, domain, 0, rows);
    }

    /// Adds or replaces a weight map. One by point and one by corner may
    /// have the same name.
    pub fn set_weight_map(&mut self, name: &str, domain: Domain, rows: Vec<Option<[f64; 1]>>) {
        self.set_map(stream::MAP_WEIGHT, name, domain, 0, rows);
    }

    /// Adds or replaces a color map, `[r, g, b, a]`. `has_alpha` says that
    /// the alpha is a value of its own.
    pub fn set_color_map(
        &mut self,
        name: &str,
        domain: Domain,
        has_alpha: bool,
        rows: Vec<Option<[f64; 4]>>,
    ) {
        let flags = if has_alpha { flag::RGBA } else { 0 };
        self.set_map(stream::MAP_COLOR, name, domain, flags, rows);
    }

    /// Adds or replaces a morph map, a value per point: an offset, or a
    /// position when `absolute`.
    pub fn set_morph_map(&mut self, name: &str, absolute: bool, rows: Vec<Option<[f64; 3]>>) {
        let flags = if absolute { flag::ABSOLUTE } else { 0 };
        self.set_map(stream::MAP_MORPH, name, Domain::Point, flags, rows);
    }

    /// Takes away the maps of `kind` ([`stream::MAP_UV`] and its siblings)
    /// with this name.
    pub fn remove_map(&mut self, kind: u32, name: &str) {
        let Some(name) = self.names.iter().position(|own| own == name) else {
            return;
        };
        let before = self.entries.len();
        self.entries
            .retain(|entry| entry.kind != kind || entry.name != name as u32);
        self.changed |= self.entries.len() != before;
    }

    /// Replaces the edge weights: each edge as its two points, and its
    /// weight.
    pub fn set_edge_weights(&mut self, edges: impl IntoIterator<Item = ([u32; 2], f64)>) {
        let split = |(edge, weight): ([u32; 2], f64)| (edge, [weight]);
        let (edges, weights): (Vec<_>, Vec<_>) = edges.into_iter().map(split).unzip();
        self.set(stream::CREASE_EDGES, domain::EDGE, NONE, 0, edges);
        self.set(stream::CREASE_WEIGHTS, domain::EDGE, NONE, 0, weights);
    }

    /// Points a tool leaves selected. Without a selection of the tool's own,
    /// what came from the selected points, edges or polygons is selected.
    pub fn select_points(&mut self, points: Vec<u32>) {
        self.select(domain::POINT, rows(points));
    }

    /// Edges a tool leaves selected, each as its two points.
    pub fn select_edges(&mut self, edges: Vec<[u32; 2]>) {
        self.select(domain::EDGE, edges);
    }

    /// Polygons a tool leaves selected.
    pub fn select_polygons(&mut self, polygons: Vec<u32>) {
        self.select(domain::POLYGON, rows(polygons));
    }

    /// Sets an array the functions above don't cover: its kind from
    /// [`stream`] and a row per polygon or point, whichever that kind has.
    /// Operandi refuses a result with an array that doesn't add up.
    pub fn set_stream<T: Plain, const N: usize>(&mut self, kind: u32, rows: Vec<[T; N]>) {
        let polygons = (stream::FACE_MATERIAL..=stream::FACE_FLAGS).contains(&kind);
        let domain = if polygons {
            domain::POLYGON
        } else {
            domain::POINT
        };
        self.set(kind, domain, NONE, 0, rows);
    }

    fn select<const N: usize>(&mut self, domain: u32, rows: Vec<[u32; N]>) {
        self.entries.retain(|entry| entry.kind != stream::SELECTED);
        self.set(stream::SELECTED, domain, NONE, 0, rows);
    }

    fn set_column<T: Plain>(&mut self, kind: u32, column: Vec<T>) {
        self.set(kind, domain::POLYGON, NONE, 0, rows(column));
    }

    fn set_map<const N: usize>(
        &mut self,
        kind: u32,
        name: &str,
        domain: Domain,
        flags: u32,
        values: Vec<Option<[f64; N]>>,
    ) {
        let name = self.name(name);
        let present: Vec<u8> = values.iter().map(|v| u8::from(v.is_some())).collect();
        let rows = values.into_iter().map(|v| v.unwrap_or([0.0; N])).collect();
        self.set::<f64, N>(kind, domain.code(), name, flags, rows);
        if present.contains(&0) {
            self.entries.last_mut().expect("just set").present = Some(present);
        }
    }

    /// Puts an array last, in place of the one with the same kind, domain
    /// and name.
    fn set<T: Plain, const N: usize>(
        &mut self,
        kind: u32,
        domain: u32,
        name: u32,
        flags: u32,
        rows: Vec<[T; N]>,
    ) {
        self.changed = true;
        self.entries
            .retain(|e| (e.kind, e.domain, e.name) != (kind, domain, name));
        self.entries.push(Entry {
            kind,
            domain,
            name,
            flags,
            rows: Some(Box::new(rows)),
            present: None,
        });
    }

    /// The result, or `None` when nothing changed.
    pub(crate) fn changes(self) -> Option<Packed> {
        let changed = self.changed || self.points_changed || self.polygons.is_some();
        changed.then(|| self.packed())
    }

    /// The result, changed or not.
    pub(crate) fn packed(mut self) -> Packed {
        // Once polygons or the number of points change, nothing but the
        // sources says which point is which.
        if self.polygons.is_some() && self.points_from.is_none() {
            self.points_from = Some((0..self.input_points as u32).map(|p| [p]).collect());
        }
        if self.points_changed {
            let points = std::mem::take(&mut self.points);
            self.set(stream::POSITIONS, domain::POINT, NONE, 0, points);
        }
        if let Some(from) = self.points_from.take() {
            self.set(stream::SOURCE_POINTS, domain::POINT, NONE, 0, from);
        }
        if let Some(polygons) = self.polygons.take() {
            let (corner, polygon) = (domain::CORNER, domain::POLYGON);
            self.set(stream::FACE_OFFSETS, polygon, NONE, 0, polygons.offsets);
            self.set(stream::CORNER_POINTS, corner, NONE, 0, polygons.corners);
            self.set(stream::SOURCE_POLYGONS, polygon, NONE, 0, polygons.from);
        }
        if !self.names.is_empty() {
            let mut ends = vec![[0]];
            let mut text = Vec::new();
            for name in &self.names {
                text.extend(name.bytes().map(|byte| [byte]));
                ends.push([text.len() as u32]);
            }
            self.set(stream::STRING_ENDS, domain::NONE, NONE, 0, ends);
            self.set(stream::STRING_BYTES, domain::NONE, NONE, 0, text);
        }
        Packed::new(self.basis, self.entries)
    }
}

impl Default for Edit {
    fn default() -> Self {
        Self::new()
    }
}

/// A column of single numbers as rows of one.
fn rows<T>(column: Vec<T>) -> Vec<[T; 1]> {
    // The compiler makes this the same allocation.
    column.into_iter().map(|value| [value]).collect()
}

/// A result packet with every array's place worked out, so that each is
/// written once, into the memory Operandi gives.
pub(crate) struct Packed {
    basis: u64,
    /// Each array with where its rows and its presence bytes go.
    entries: Vec<(Entry, usize, usize)>,
    pub(crate) bytes: usize,
}

impl Packed {
    fn new(basis: u64, entries: Vec<Entry>) -> Self {
        let mut at = HEADER_BYTES + entries.len() * ENTRY_BYTES;
        let mut place = |bytes: usize| {
            let start = at;
            at = (at + bytes).next_multiple_of(ALIGN);
            start
        };
        let mut planned = Vec::with_capacity(entries.len());
        for entry in entries {
            let rows = entry.rows.as_ref().map_or(0, |r| place(r.bytes().len()));
            let present = entry.present.as_ref().map_or(0, |p| place(p.len()));
            planned.push((entry, rows, present));
        }
        Self {
            basis,
            entries: planned,
            bytes: at,
        }
    }

    /// Writes the packet into `out`: [`Packed::bytes`] zeroed bytes.
    pub(crate) fn write(&self, out: &mut [u8]) {
        let mut head = Vec::with_capacity(HEADER_BYTES + self.entries.len() * ENTRY_BYTES);
        head.extend_from_slice(&MAGIC);
        for value in [MAJOR, MINOR, HEADER_BYTES as u32, ENTRY_BYTES as u32] {
            value.put(&mut head);
        }
        for value in [self.bytes as u64, self.basis, HEADER_BYTES as u64] {
            value.put(&mut head);
        }
        const MESHES: u32 = 1;
        for value in [self.entries.len() as u32, MESHES, 0, 0] {
            value.put(&mut head);
        }
        for (entry, start, present_start) in &self.entries {
            // A kept array has no rows; its type says nothing.
            let (element, width, count) = entry.rows.as_ref().map_or((1, 1, 0), |rows| {
                (rows.element() as u32, rows.width(), rows.count())
            });
            let words = [
                MAIN,
                entry.kind,
                element,
                width,
                entry.name,
                entry.domain,
                entry.flags,
                0,
            ];
            for value in words {
                value.put(&mut head);
            }
            for value in [*start as u64, count as u64, *present_start as u64, 0] {
                value.put(&mut head);
            }
            let mut fill = |start: usize, bytes: &[u8]| {
                out[start..][..bytes.len()].copy_from_slice(bytes);
            };
            if let Some(rows) = &entry.rows {
                fill(*start, rows.bytes());
            }
            if let Some(present) = &entry.present {
                fill(*present_start, present);
            }
        }
        out[..head.len()].copy_from_slice(&head);
    }
}
