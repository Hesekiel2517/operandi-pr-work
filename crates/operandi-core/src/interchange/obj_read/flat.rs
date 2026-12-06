//! Import as Static Mesh (HS-15), read flat: the file's polygons go into a
//! few file-wide lists (corners, a UV number and a normal per corner, a
//! material number per polygon) instead of a record with its own lists per
//! polygon, and each static item's packed mesh is built straight from its
//! stretch of those lists (`PackedBuilder`). A scan of tens of millions of
//! triangles then never exists as a heap object per polygon.
//!
//! The direct route takes an item whose polygons are all triangles and
//! whose mesh is plain (no edge shared by more than two triangles or run
//! the same way twice). Any other item is handed over as the `RawMesh` the
//! record-per-polygon reader makes, to be built the way every other import
//! is, so the two routes give the same scene (`obj_read_tests.rs` checks
//! them against each other).
use super::{
    FileLists, LineError, MaterialStatements, PieceCounts, PieceStart, PointTables,
    STATIC_ITEM_TRIANGLES, count_piece, cut_at_line_ends, join_continuations, material_statements,
    mesh_cuts, piece_starts, read_points, resolve, smooth_word, statement,
};
use crate::fxhash::FxHashMap;
use crate::interchange::import_steps::{BUILDING_MESHES, READING_CONTENTS, Steps};
use crate::interchange::{IMPORTED_NORMAL_MAP, RawFace, RawMesh, UV_MAP};
use crate::packed_mesh::{PACK_MIN_POLYGONS, PackedBuilder};
use crate::{CornerNormal, MeshSlot, NormalRow, Result};
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::atomic::Ordering;

/// In a per-corner UV list: this corner has no UV.
const NO_UV: u32 = u32::MAX;

/// Corners of the only polygons the direct route builds.
const TRIANGLE: usize = 3;

/// Corners a core marks at a time when an item's points are numbered.
const MARK_BLOCK: usize = 1 << 14;

/// Polygons as flat lists, in file order: one piece's, then the file's.
#[derive(Default)]
struct Polygons {
    /// Corners of each polygon.
    sizes: Vec<u32>,
    /// Every polygon's points one after another, by file-wide number.
    corners: Vec<u32>,
    /// Per corner, its `vt` number or [`NO_UV`]; all of a polygon's corners
    /// have one or none does. Empty when the file has no `vt` lines.
    uv: Vec<u32>,
    /// Per corner, its `vn` normal as written. Empty when the file has no
    /// `vn` lines.
    normals: Vec<CornerNormal>,
    /// Per polygon, its material's place in `names`.
    material: Vec<u32>,
    names: Vec<String>,
    smooth: Vec<bool>,
}

/// One static item: a stretch of the file's polygons.
#[derive(Clone)]
struct StaticItem {
    name: String,
    polygons: Range<usize>,
    corners: Range<usize>,
}

/// What [`StaticSource::build`] made of an item.
pub(in crate::interchange) enum StaticBuilt {
    /// The item's packed mesh, checked.
    Slot(MeshSlot),
    /// Not a plain all-triangle item: build it the way other imports are.
    Raw(RawMesh),
    /// Nothing to import (the notes say why).
    Nothing,
}

/// An OBJ file read for Import as Static Mesh, its items not yet built.
pub(in crate::interchange) struct StaticSource {
    positions: Vec<DVec3>,
    texcoords: Vec<DVec2>,
    polygons: Polygons,
    items: Vec<StaticItem>,
    point_numbers: PointTables,
    uv_numbers: PointTables,
}

/// Reads an OBJ file's text for Import as Static Mesh, in pieces of about
/// `piece_bytes` on every core (the passes of `read_in_pieces`). With
/// `normals` (Import Normals) off the `vn` lines are still read and
/// checked, but no corner keeps one.
pub(in crate::interchange) fn read_static(
    bytes: &[u8],
    stem: &str,
    normals: bool,
    notes: &mut Vec<String>,
    piece_bytes: usize,
    steps: Steps,
) -> Result<(StaticSource, MaterialStatements)> {
    use super::{PASS_COUNT, PASS_POINTS, PASS_POLYGONS, PASS_SPLIT};
    let pass =
        |share: f32, text: &str| steps.within(READING_CONTENTS, BUILDING_MESHES, share, text);
    pass(PASS_COUNT, "Reading points and polygons")?;
    let texts: Vec<Cow<'_, str>> = cut_at_line_ends(bytes, piece_bytes)
        .into_par_iter()
        .map(|piece| join_continuations(String::from_utf8_lossy(piece)))
        .collect();
    let pieces: Vec<&str> = texts.iter().map(|t| t.as_ref()).collect();
    let counts: Vec<PieceCounts> = pieces.par_iter().map(|p| count_piece(p)).collect();
    let starts = piece_starts(&counts);
    pass(PASS_POINTS, "Reading points")?;
    let (lists, point_error) = read_points(&pieces, &counts, &starts);
    pass(PASS_POLYGONS, "Reading polygons")?;
    let read: Vec<std::result::Result<Polygons, LineError>> = pieces
        .par_iter()
        .zip(&starts)
        .map(|(piece, start)| read_piece(piece, start, &lists, normals))
        .collect();
    let first_error = read
        .iter()
        .filter_map(|r| r.as_ref().err())
        .chain(point_error.as_ref())
        .min_by_key(|e| e.line);
    if let Some(e) = first_error {
        return Err(format!("OBJ line {}: {}", e.line, e.message));
    }
    pass(PASS_SPLIT, "Sorting polygons into meshes")?;
    let polygons = joined(read.into_iter().map(|r| r.unwrap_or_default()).collect());
    // HS-15: objects only; the groups option is ignored.
    let cuts = mesh_cuts(&counts, &starts, stem, false);
    let items = static_items(&polygons.sizes, &cuts);
    let lines_skipped: usize = counts.iter().map(|c| c.lines_and_points).sum();
    if lines_skipped > 0 {
        notes.push(format!("Skipped {lines_skipped} OBJ line/point element(s)"));
    }
    let source = StaticSource {
        point_numbers: PointTables::new(lists.positions.len()),
        uv_numbers: PointTables::new(lists.texcoords.len()),
        positions: lists.positions,
        texcoords: lists.texcoords,
        polygons,
        items,
    };
    Ok((source, material_statements(&counts)))
}

/// One piece's polygons (pass 3), with file-wide point and `vt` numbers.
/// Reads each `f` line as `read_polygon` does.
fn read_piece(
    piece: &str,
    start: &PieceStart,
    lists: &FileLists,
    keep_normals: bool,
) -> std::result::Result<Polygons, LineError> {
    let has_uv = !lists.texcoords.is_empty();
    let has_normals = keep_normals && !lists.normals.is_empty();
    let mut out = Polygons {
        names: vec![start.material.clone()],
        ..Polygons::default()
    };
    let (mut points, mut uvs, mut normals) = (start.points, start.texcoords, start.normals);
    let mut material = 0u32;
    let mut smooth = start.smooth;
    let optional = |part: Option<&str>, count: usize| match part {
        Some(s) if !s.is_empty() => resolve(Some(s), count).map(Some),
        _ => Ok(None),
    };
    for (number, raw) in piece.lines().enumerate() {
        let (line, Some(keyword)) = statement(raw) else {
            continue;
        };
        let mut words = line.split_whitespace().skip(1);
        match keyword {
            "v" => points += 1,
            "vt" => uvs += 1,
            "vn" => normals += 1,
            "f" | "fo" => {
                let first = out.corners.len();
                let mut all_uv = true;
                for corner in words {
                    let mut parts = corner.split('/');
                    let corner = (|| {
                        let p = resolve(parts.next(), points)?;
                        let t = optional(parts.next(), uvs)?;
                        let n = optional(parts.next(), normals)?;
                        Ok((p, t, n))
                    })();
                    let (p, t, n) = corner.map_err(|message| LineError {
                        line: start.line + number + 1,
                        message,
                    })?;
                    out.corners.push(p as u32);
                    all_uv &= t.is_some();
                    if has_uv {
                        out.uv.push(t.map_or(NO_UV, |t| t as u32));
                    }
                    if has_normals {
                        out.normals.push(n.map(|n| lists.normals[n]).into());
                    }
                }
                // A polygon keeps UVs only when every corner names one.
                if has_uv && !all_uv {
                    out.uv[first..].fill(NO_UV);
                }
                out.sizes.push((out.corners.len() - first) as u32);
                out.material.push(material);
                out.smooth.push(smooth);
            }
            "usemtl" => {
                let name = line["usemtl".len()..].trim();
                material = match out.names.iter().position(|n| n == name) {
                    Some(at) => at as u32,
                    None => {
                        out.names.push(name.to_owned());
                        out.names.len() as u32 - 1
                    }
                };
            }
            "s" => smooth = smooth_word(words.next()),
            _ => {}
        }
    }
    Ok(out)
}

/// The pieces' polygons as one set of lists in file order, each list moved
/// a piece's block at a time, with one table of material names.
fn joined(pieces: Vec<Polygons>) -> Polygons {
    let total = |f: fn(&Polygons) -> usize| pieces.iter().map(f).sum::<usize>();
    let mut all = Polygons {
        sizes: Vec::with_capacity(total(|p| p.sizes.len())),
        corners: Vec::with_capacity(total(|p| p.corners.len())),
        uv: Vec::with_capacity(total(|p| p.uv.len())),
        normals: Vec::with_capacity(total(|p| p.normals.len())),
        material: Vec::with_capacity(total(|p| p.material.len())),
        names: Vec::new(),
        smooth: Vec::with_capacity(total(|p| p.smooth.len())),
    };
    let mut place: FxHashMap<String, u32> = FxHashMap::default();
    for piece in pieces {
        all.sizes.extend_from_slice(&piece.sizes);
        all.corners.extend_from_slice(&piece.corners);
        all.uv.extend_from_slice(&piece.uv);
        all.normals.extend_from_slice(&piece.normals);
        all.smooth.extend_from_slice(&piece.smooth);
        // The piece's material numbers as numbers in the file's table.
        let numbers: Vec<u32> = piece
            .names
            .into_iter()
            .map(|name| match place.get(&name) {
                Some(&at) => at,
                None => {
                    let at = all.names.len() as u32;
                    all.names.push(name.clone());
                    place.insert(name, at);
                    at
                }
            })
            .collect();
        all.material
            .extend(piece.material.iter().map(|&m| numbers[m as usize]));
    }
    all
}

/// HS-15: the file's objects (cut at `cuts`) packed into static items in
/// file order, as `pack_static` packs them: an object joins the current
/// item until that item holds more than [`STATIC_ITEM_TRIANGLES`]
/// triangles, objects without polygons are left out, and an item takes its
/// first object's name. Joined objects follow one another in the file, so
/// each item is one stretch of the polygon lists.
fn static_items(sizes: &[u32], cuts: &[(usize, String)]) -> Vec<StaticItem> {
    let mut items: Vec<StaticItem> = Vec::new();
    let mut triangles = 0usize;
    let mut corner = 0usize;
    for (i, (from, name)) in cuts.iter().enumerate() {
        let to = cuts.get(i + 1).map_or(sizes.len(), |next| next.0);
        if from == &to {
            continue;
        }
        let object = &sizes[*from..to];
        let corners: usize = object.par_iter().map(|&s| s as usize).sum();
        let more: usize = object
            .par_iter()
            .map(|&s| (s as usize).saturating_sub(2))
            .sum();
        match items.last_mut() {
            Some(item) if triangles <= STATIC_ITEM_TRIANGLES => {
                item.polygons.end = to;
                item.corners.end = corner + corners;
                triangles += more;
            }
            _ => {
                items.push(StaticItem {
                    name: name.clone(),
                    polygons: *from..to,
                    corners: corner..corner + corners,
                });
                triangles = more;
            }
        }
        corner += corners;
    }
    items
}

impl PointTables {
    /// `localize` for a flat list: the file-wide numbers `corners` uses,
    /// in file order, with `corners` renumbered to places in that list.
    /// [`NO_UV`] entries are left alone.
    fn localize_corners(&mut self, corners: &mut [u32]) -> Vec<u32> {
        self.items += 1;
        let item = self.items;
        let seen_by = &self.seen_by;
        let mut used: Vec<u32> = corners
            .par_chunks(MARK_BLOCK)
            .fold(Vec::new, |mut found, block| {
                for &v in block {
                    if v != NO_UV && seen_by[v as usize].swap(item, Ordering::Relaxed) != item {
                        found.push(v);
                    }
                }
                found
            })
            .reduce(Vec::new, |mut a, mut b| {
                a.append(&mut b);
                a
            });
        used.par_sort_unstable();
        for (i, &p) in used.iter().enumerate() {
            self.local[p as usize] = i as u32;
        }
        let local = &self.local;
        corners.par_iter_mut().for_each(|v| {
            if *v != NO_UV {
                *v = local[*v as usize];
            }
        });
        used
    }
}

/// The entries of a per-corner list that belong to kept triangles.
fn kept_corners<T: Copy + Send + Sync>(all: &[T], kept: &[bool]) -> Vec<T> {
    all.as_chunks::<TRIANGLE>()
        .0
        .iter()
        .zip(kept)
        .filter(|(_, kept)| **kept)
        .flat_map(|(corners, _)| corners.iter().copied())
        .collect()
}

impl StaticSource {
    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    /// Polygons the file gives item `index`.
    pub fn polygon_count(&self, index: usize) -> usize {
        self.items[index].polygons.len()
    }

    pub fn name(&self, index: usize) -> &str {
        &self.items[index].name
    }

    /// Every point of the file, for the unit and up-axis change.
    pub fn positions_mut(&mut self) -> &mut [DVec3] {
        &mut self.positions
    }

    /// Every corner's normal, for the up-axis turn.
    pub fn normals_mut(&mut self) -> &mut [CornerNormal] {
        &mut self.polygons.normals
    }

    /// Builds item `index`. Its notes are added to `notes` only when the
    /// item is settled here; a [`StaticBuilt::Raw`] item's notes come from
    /// building that.
    pub fn build(&mut self, index: usize, notes: &mut Vec<String>) -> Result<StaticBuilt> {
        let item = self.items[index].clone();
        let sizes = &self.polygons.sizes[item.polygons.clone()];
        // A small item stays in its full form (`worth_packing`).
        let direct =
            sizes.len() >= PACK_MIN_POLYGONS && sizes.par_iter().all(|&s| s as usize == TRIANGLE);
        let mut own_notes = Vec::new();
        match direct.then(|| self.direct(&item, &mut own_notes)) {
            Some(Ok(Some(built))) => {
                notes.append(&mut own_notes);
                Ok(built)
            }
            Some(Err(e)) => Err(e),
            Some(Ok(None)) | None => Ok(StaticBuilt::Raw(self.raw(&item))),
        }
    }

    /// The direct route (see the module notes) for an item of triangles:
    /// what `build_mesh`, `finish_mesh` and packing make of it, or `None`
    /// when the item is not plain and has to go the long way round.
    fn direct(
        &mut self,
        item: &StaticItem,
        notes: &mut Vec<String>,
    ) -> Result<Option<StaticBuilt>> {
        let name = &item.name;
        let file_corners = &self.polygons.corners[item.corners.clone()];
        let mut corners = file_corners.to_vec();
        let mut used = self.point_numbers.localize_corners(&mut corners);
        // A mesh over the size limit is left out with a note.
        if let Some(e) = crate::mesh_too_big(used.len(), item.polygons.len()) {
            notes.push(format!("{name}: left out. {e}"));
            return Ok(Some(StaticBuilt::Nothing));
        }
        let positions = &self.positions;
        if used.par_iter().any(|&p| !positions[p as usize].is_finite()) {
            return Err(format!("{name}: non-finite point coordinates"));
        }
        // A triangle that names a point twice has fewer than three
        // corners once repeats collapse: skipped, as `clean_face` skips it.
        let kept: Vec<bool> = corners
            .par_chunks_exact(TRIANGLE)
            .map(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
            .collect();
        let count = kept.par_iter().filter(|kept| **kept).count();
        let skipped = kept.len() - count;
        if skipped > 0 {
            notes.push(format!(
                "{name}: skipped {skipped} point/line element(s) with fewer than 3 corners"
            ));
            // Only points a kept triangle uses stay, in file order.
            corners = kept_corners(file_corners, &kept);
            used = self.point_numbers.localize_corners(&mut corners);
        }
        if count == 0 {
            return Ok(Some(StaticBuilt::Nothing));
        }
        if count < PACK_MIN_POLYGONS {
            return Ok(None);
        }
        let points: Vec<DVec3> = used.par_iter().map(|&p| positions[p as usize]).collect();
        let degenerate: BTreeSet<u32> = (0..count as u32)
            .into_par_iter()
            .filter(|&f| {
                let triangle = &corners[f as usize * TRIANGLE..][..TRIANGLE];
                crate::mesh::polygon_normal(&points, triangle) == DVec3::ZERO
            })
            .collect::<Vec<u32>>()
            .into_iter()
            .collect();
        if !degenerate.is_empty() {
            notes.push(format!(
                "{name}: {} zero-area polygon(s) kept as degenerate",
                degenerate.len()
            ));
        }

        let mut builder = PackedBuilder::with_capacity(count, count * TRIANGLE);
        builder.set_points(points);
        let polygons = &self.polygons;
        let mut triangles = corners.as_chunks::<TRIANGLE>().0.iter();
        for (f, _) in item.polygons.clone().zip(&kept).filter(|(_, k)| **k) {
            let triangle = triangles.next().expect("a triangle per kept polygon");
            let material = &polygons.names[polygons.material[f] as usize];
            if builder
                .push_polygon(triangle, material, polygons.smooth[f], None)
                .is_err()
            {
                return Ok(None);
            }
        }
        if !polygons.uv.is_empty() {
            let mut uv = kept_corners(&polygons.uv[item.corners.clone()], &kept);
            if uv.par_iter().any(|&t| t != NO_UV) {
                let used = self.uv_numbers.localize_corners(&mut uv);
                let texcoords = &self.texcoords;
                let values: Vec<DVec2> = used.iter().map(|&t| texcoords[t as usize]).collect();
                let corners = uv.iter().map(|&t| (t != NO_UV).then_some(t));
                builder.uv_map_indexed(UV_MAP, &values, corners)?;
            }
        }
        let attributes = builder.attributes_mut();
        attributes.degenerate_faces = degenerate;
        // As `normal_rows`: no map unless some corner of the item (a
        // skipped triangle's included) has a normal.
        let normals = polygons.normals.get(item.corners.clone()).unwrap_or(&[]);
        if normals.par_iter().any(|n| n.is_some()) {
            let rows: Vec<NormalRow> = normals
                .par_chunks_exact(TRIANGLE)
                .zip(&kept)
                .filter(|(_, kept)| **kept)
                .map(|(row, _)| row.iter().copied().collect())
                .collect();
            attributes.normal_map_order = vec![IMPORTED_NORMAL_MAP.to_owned()];
            attributes
                .corner_normals
                .insert(IMPORTED_NORMAL_MAP.to_owned(), rows);
        }
        let slot = MeshSlot::from_packed(builder.finish()?);
        // Not plain (an edge three triangles share, say), or not valid:
        // the long way round lists the edges or words the error.
        Ok(match slot.validate_plain() {
            Some(Ok(())) => Some(StaticBuilt::Slot(slot)),
            _ => None,
        })
    }

    /// Item `item` as the record-per-polygon reader hands it over
    /// (`pack_static`, then `PointTables::localize`).
    fn raw(&mut self, item: &StaticItem) -> RawMesh {
        let polygons = &self.polygons;
        let mut corners = polygons.corners[item.corners.clone()].to_vec();
        let used = self.point_numbers.localize_corners(&mut corners);
        let uv = polygons.uv.get(item.corners.clone()).unwrap_or(&[]);
        let mut at = 0;
        let faces = item
            .polygons
            .clone()
            .map(|f| {
                let own = at..at + polygons.sizes[f] as usize;
                at = own.end;
                let has_uv = uv.get(own.start).is_some_and(|&t| t != NO_UV) && !own.is_empty();
                RawFace {
                    uv: has_uv.then(|| {
                        uv[own.clone()]
                            .iter()
                            .map(|&t| self.texcoords[t as usize])
                            .collect()
                    }),
                    vertices: corners[own].to_vec(),
                    material: polygons.names[polygons.material[f] as usize].clone(),
                    smooth: polygons.smooth[f],
                }
            })
            .collect();
        RawMesh {
            name: item.name.clone(),
            points: used.iter().map(|&p| self.positions[p as usize]).collect(),
            faces,
            corner_normals: polygons
                .normals
                .get(item.corners.clone())
                .unwrap_or(&[])
                .to_vec(),
            static_mesh: true,
            ..Default::default()
        }
    }
}
