//! Import as Static Mesh (HS-15), read flat: the file's polygons go into a
//! few file-wide lists (corners, a UV number and a normal per corner, a
//! material number per polygon) instead of a record with its own lists per
//! polygon, and each static item's packed mesh is built straight from its
//! stretch of those lists (`PackedBuilder`). A scan of tens of millions of
//! triangles then never exists as a heap object per polygon.
//!
//! The direct route takes an item of ordinary polygons (no polygon naming
//! a point twice unless it collapses to nothing) whose mesh comes out
//! plain: no edge shared by more than two polygons or run the same way
//! twice. Polygons with more than three corners are cut into triangles by
//! the same routine Change Type uses (`triangulate_polygon`), each on its
//! own, on every core. Any other item, and any item with a polygon that
//! routine refuses, is handed over as the `RawMesh` the record-per-polygon
//! reader makes, to be built the way every other import is, so the two
//! routes give the same scene (`obj_static_tests.rs` checks them against
//! each other).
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

/// Corners of a triangle.
const TRIANGLE: usize = 3;

/// Kept polygons a core checks and cuts into triangles at a time.
const CUT_BLOCK: usize = 1 << 12;

/// Up to this many corners a polygon's points are compared pair by pair;
/// longer ones are sorted.
const PAIRWISE_CORNERS: usize = 8;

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

/// What the direct route does with one polygon as the file wrote it.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    /// No point twice: kept as it is.
    Keep,
    /// Fewer than three different points: skipped, as `clean_face` skips it.
    Skip,
    /// Names a point twice and still has three (repeats to collapse, or a
    /// keyhole to split), or has too many corners: the long way round.
    Other,
}

fn fate(corners: &[u32]) -> Fate {
    if corners.len() > crate::interchange::MOST_CORNERS {
        return Fate::Other;
    }
    let distinct = if corners.len() <= PAIRWISE_CORNERS {
        (0..corners.len())
            .filter(|&i| !corners[..i].contains(&corners[i]))
            .count()
    } else {
        let mut sorted = corners.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        sorted.len()
    };
    if distinct < TRIANGLE {
        Fate::Skip
    } else if distinct == corners.len() {
        Fate::Keep
    } else {
        Fate::Other
    }
}

/// The polygons one block of kept polygons becomes. A corner is named by
/// its place in the item's list of kept corners, so its point, UV and
/// normal are all found from it.
#[derive(Default)]
struct Cut {
    /// Corners of the polygon that takes each kept polygon's place: the
    /// polygon itself, or the first triangle cut from it.
    first_sizes: Vec<u32>,
    first: Vec<u32>,
    /// The other triangles, three corners each, and the kept polygon each
    /// was cut from. They follow every `first` polygon, as Triple appends
    /// them.
    extra: Vec<u32>,
    extra_of: Vec<u32>,
    /// Kept polygons with no area: listed, never cut.
    degenerate: Vec<u32>,
}

/// Cuts kept polygons `block` (their corners are `corners[starts[k]..
/// starts[k + 1]]`, as point numbers into `points`). `None` when
/// `triangulate_polygon` refuses one.
fn cut_block(
    block: std::ops::Range<usize>,
    starts: &[usize],
    corners: &[u32],
    points: &[DVec3],
) -> Option<Cut> {
    let mut cut = Cut::default();
    let mut positions = Vec::new();
    for k in block {
        let (from, to) = (starts[k], starts[k + 1]);
        let polygon = &corners[from..to];
        let whole = |cut: &mut Cut| {
            cut.first_sizes.push((to - from) as u32);
            cut.first.extend(from as u32..to as u32);
        };
        if crate::mesh::polygon_normal(points, polygon) == DVec3::ZERO {
            cut.degenerate.push(k as u32);
            whole(&mut cut);
        } else if polygon.len() == TRIANGLE {
            whole(&mut cut);
        } else {
            positions.clear();
            positions.extend(polygon.iter().map(|&p| points[p as usize]));
            // No diagonal is forbidden here: one that doubles an edge of
            // the mesh leaves that edge with three uses, and the item
            // then fails the plain check and goes the long way round.
            let triangles =
                crate::polygon_triple::triangulate_polygon(&positions, |_, _| false).ok()?;
            let place = |t: &[usize; TRIANGLE]| t.map(|corner| (from + corner) as u32);
            cut.first_sizes.push(TRIANGLE as u32);
            cut.first.extend(place(&triangles[0]));
            for triangle in &triangles[1..] {
                cut.extra.extend(place(triangle));
                cut.extra_of.push(k as u32);
            }
        }
    }
    Some(cut)
}

/// The finished polygons' normal rows from the kept corners' normals, in
/// the finished order: the polygons in the kept ones' places, then the
/// triangles cut off them.
fn normal_rows(cuts: &[Cut], kept_normals: &[CornerNormal]) -> Vec<NormalRow> {
    let row = |places: &[u32]| -> NormalRow {
        places.iter().map(|&c| kept_normals[c as usize]).collect()
    };
    let mut rows: Vec<NormalRow> = Vec::new();
    for cut in cuts {
        let mut at = 0;
        for &size in &cut.first_sizes {
            rows.push(row(&cut.first[at..at + size as usize]));
            at += size as usize;
        }
    }
    for cut in cuts {
        rows.extend(cut.extra.as_chunks::<TRIANGLE>().0.iter().map(|t| row(t)));
    }
    rows
}

/// Where each of an item's polygons starts in its corner lists (one more
/// entry than polygons), and what the direct route does with each.
fn starts_and_fates(sizes: &[u32], corners: &[u32]) -> (Vec<usize>, Vec<Fate>) {
    let mut starts = Vec::with_capacity(sizes.len() + 1);
    starts.push(0usize);
    for &size in sizes {
        starts.push(starts[starts.len() - 1] + size as usize);
    }
    let fates = (0..sizes.len())
        .into_par_iter()
        .map(|f| fate(&corners[starts[f]..starts[f + 1]]))
        .collect();
    (starts, fates)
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
        // A small item stays in its full form (`worth_packing`).
        let direct = item.polygons.len() >= PACK_MIN_POLYGONS;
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

    /// The direct route (see the module notes): what `build_mesh`,
    /// `finish_mesh`, triangulating and packing make of the item, or `None`
    /// when it has to go the long way round.
    fn direct(
        &mut self,
        item: &StaticItem,
        notes: &mut Vec<String>,
    ) -> Result<Option<StaticBuilt>> {
        let name = &item.name;
        let polygons = &self.polygons;
        let sizes = &polygons.sizes[item.polygons.clone()];
        let file_corners = &polygons.corners[item.corners.clone()];
        if u32::try_from(file_corners.len()).is_err() {
            return Ok(None);
        }
        let (mut starts, fates) = starts_and_fates(sizes, file_corners);
        if fates.contains(&Fate::Other) {
            return Ok(None);
        }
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
        // The kept polygons, by their place in the item.
        let kept: Vec<usize> = (0..sizes.len())
            .filter(|&f| fates[f] == Fate::Keep)
            .collect();
        let skipped = sizes.len() - kept.len();
        // The item's place in a per-corner list for every kept corner.
        let kept_places: Vec<u32> = if skipped == 0 {
            Vec::new()
        } else {
            kept.iter()
                .flat_map(|&f| starts[f] as u32..starts[f + 1] as u32)
                .collect()
        };
        // A per-corner list of the item cut down to the kept corners.
        fn kept_of<T: Copy + Send + Sync>(all: &[T], places: &[u32], skipped: usize) -> Vec<T> {
            match skipped {
                0 => all.to_vec(),
                _ => places.par_iter().map(|&at| all[at as usize]).collect(),
            }
        }
        if skipped > 0 {
            notes.push(format!(
                "{name}: skipped {skipped} point/line element(s) with fewer than 3 corners"
            ));
            // Only points a kept polygon uses stay, in file order.
            corners = kept_of(file_corners, &kept_places, skipped);
            used = self.point_numbers.localize_corners(&mut corners);
            starts = Vec::with_capacity(kept.len() + 1);
            starts.push(0);
            for &f in &kept {
                starts.push(starts[starts.len() - 1] + sizes[f] as usize);
            }
        }
        if kept.is_empty() {
            return Ok(Some(StaticBuilt::Nothing));
        }
        if kept.len() < PACK_MIN_POLYGONS {
            return Ok(None);
        }
        let points: Vec<DVec3> = used.par_iter().map(|&p| positions[p as usize]).collect();
        let blocks: Vec<std::ops::Range<usize>> = (0..kept.len())
            .step_by(CUT_BLOCK)
            .map(|from| from..(from + CUT_BLOCK).min(kept.len()))
            .collect();
        let cuts: Option<Vec<Cut>> = blocks
            .into_par_iter()
            .map(|block| cut_block(block, &starts, &corners, &points))
            .collect();
        let Some(cuts) = cuts else {
            return Ok(None);
        };
        let degenerate: BTreeSet<u32> = cuts
            .iter()
            .flat_map(|cut| cut.degenerate.iter().copied())
            .collect();
        if !degenerate.is_empty() {
            notes.push(format!(
                "{name}: {} zero-area polygon(s) kept as degenerate",
                degenerate.len()
            ));
        }

        // Every corner of the finished mesh, as a place among the kept
        // corners: the polygons standing in the kept ones' places, then
        // the triangles cut off them.
        let total = |f: fn(&Cut) -> usize| cuts.iter().map(f).sum::<usize>();
        let extra_count = total(|cut| cut.extra_of.len());
        let mut out: Vec<u32> = Vec::with_capacity(total(|cut| cut.first.len() + cut.extra.len()));
        cuts.iter()
            .for_each(|cut| out.extend_from_slice(&cut.first));
        cuts.iter()
            .for_each(|cut| out.extend_from_slice(&cut.extra));

        let mut builder = PackedBuilder::with_capacity(kept.len() + extra_count, out.len());
        builder.set_points(points);
        let tags = |k: usize| {
            let f = item.polygons.start + kept[k];
            (
                polygons.names[polygons.material[f] as usize].as_str(),
                polygons.smooth[f],
            )
        };
        let mut polygon = Vec::new();
        let mut at = 0;
        let firsts = cuts.iter().flat_map(|cut| &cut.first_sizes).enumerate();
        let extras = cuts.iter().flat_map(|cut| &cut.extra_of);
        let sized = firsts
            .map(|(k, &size)| (k, size as usize))
            .chain(extras.map(|&k| (k as usize, TRIANGLE)));
        for (k, size) in sized {
            polygon.clear();
            polygon.extend(out[at..at + size].iter().map(|&c| corners[c as usize]));
            at += size;
            let (material, smooth) = tags(k);
            if builder
                .push_polygon(&polygon, material, smooth, None)
                .is_err()
            {
                return Ok(None);
            }
        }
        if !polygons.uv.is_empty() {
            let kept_uv = kept_of(&polygons.uv[item.corners.clone()], &kept_places, skipped);
            let mut uv: Vec<u32> = out.par_iter().map(|&c| kept_uv[c as usize]).collect();
            drop(kept_uv);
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
        // skipped polygon's included) has a normal.
        let normals = polygons.normals.get(item.corners.clone()).unwrap_or(&[]);
        if normals.par_iter().any(|n| n.is_some()) {
            let kept_normals = kept_of(normals, &kept_places, skipped);
            let rows = normal_rows(&cuts, &kept_normals);
            attributes.normal_map_order = vec![IMPORTED_NORMAL_MAP.to_owned()];
            attributes
                .corner_normals
                .insert(IMPORTED_NORMAL_MAP.to_owned(), rows);
        }
        let slot = MeshSlot::from_packed(builder.finish()?);
        // Not plain (an edge three polygons share, say), or not valid:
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
