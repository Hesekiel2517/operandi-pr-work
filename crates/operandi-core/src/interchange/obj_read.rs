//! Wavefront OBJ reading: one item per `o` object (and per `g` group with
//! Import Groups as Separate Meshes on; OI-10), polygons kept as n-gons, `usemtl` names as polygon
//! materials, `s` groups as smooth shading, `vt` coordinates as the
//! Texture UV map and `vn` normals as the "Surface Normal" vertex normal
//! map (#540, OI-14..20), unless Import Normals is off (Jason 2026-12-06,
//! an Operandi-only option: the polygons then come in as from a file
//! without `vn`). Lines and points are skipped.
//!
//! Big files (a 4 GB scan has about 50 million polygons) are read on every
//! core: the text is cut into pieces at line ends and each piece is read
//! by its own thread, in three passes:
//!
//! 1. count what each piece holds (lines, points, texture coordinates,
//!    polygons) and note its object, material and smooth statements;
//! 2. read every point, texture coordinate and normal straight into its
//!    place in the file-wide lists (the counts say where each piece
//!    starts);
//! 3. read the polygons, each piece starting from the material and smooth
//!    state the statements before it left.
//!
//! The result, and the first error by line, are exactly what reading the
//! file line by line gives (`obj_read_tests.rs` checks both against the
//! old one-line-at-a-time reader).
use super::import_steps::{BUILDING_MESHES, READING_CONTENTS, Steps};
use super::{RawFace, RawMesh};
use crate::CornerNormal;
use crate::Result;
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use std::borrow::Cow;

mod flat;
#[cfg(test)]
pub(super) use flat::read_static;
pub(super) use flat::{StaticBuilt, StaticSource};

/// Size of one piece of text a thread reads. Small enough that every core
/// gets work on a file of a few hundred MB, big enough that the per-piece
/// bookkeeping is noise.
const PIECE_BYTES: usize = 4 << 20;

/// Reads an OBJ file's text, reporting each pass to `steps`
/// (import_steps.rs).
pub(super) fn read_watched(
    bytes: &[u8],
    stem: &str,
    items: ObjItems,
    normals: bool,
    notes: &mut Vec<String>,
    steps: Steps,
) -> Result<(Vec<RawMesh>, MaterialStatements)> {
    read_pieces(bytes, stem, items, normals, notes, PIECE_BYTES, steps)
}

/// The file's material statements, for its materials (obj_mtl.rs). Noted
/// while counting, so a 4 GB file takes no extra pass for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct MaterialStatements {
    /// Every `mtllib` line's text, each once, in file order.
    pub libraries: Vec<String>,
    /// Every `usemtl` name at least one polygon is read with, each once,
    /// in the order of first use; the default material left out.
    pub materials: Vec<String>,
}

/// Reads an OBJ file's text for Import as Static Mesh (HS-15; flat.rs),
/// reporting each pass to `steps`.
pub(super) fn read_static_watched(
    bytes: &[u8],
    stem: &str,
    normals: bool,
    notes: &mut Vec<String>,
    steps: Steps,
) -> Result<(StaticSource, MaterialStatements)> {
    flat::read_static(bytes, stem, normals, notes, PIECE_BYTES, steps)
}

/// What the file's objects and groups become.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ObjItems {
    /// A mesh per `o` object; with `groups`, per `g` group too (OI-10).
    Meshes { groups: bool },
    /// Import as Static Mesh (HS-15) the way it was read before flat.rs:
    /// static items of whole objects, packed in file order
    /// (`pack_static`), a record per polygon. Groups never split. Kept
    /// for the tests, which check the flat reader against it.
    #[cfg(test)]
    Static,
}

/// HS-15: an object joins the current static item until that item holds
/// more than this many triangles; the next object then starts a new one.
/// Provisional: the spec says "about 10,000" and gives two cases, objects
/// of 10,001 + 10,001 triangles (one item) and 10,050 + 10,050 (two); this
/// is between them (docs/SPECIFICATION_QUESTIONS.md).
const STATIC_ITEM_TRIANGLES: usize = 10_025;

/// HS-15: the objects packed into static items, in file order. An object
/// is never split, however big; each item takes its first object's name.
/// (The points are still the file's, so joining is joining polygons.)
/// Only the tests' reference route; `flat::static_items` packs the same
/// way for the app.
#[cfg(test)]
fn pack_static(objects: Vec<RawMesh>) -> Vec<RawMesh> {
    let mut items: Vec<RawMesh> = Vec::new();
    let mut triangles = 0;
    for mut object in objects {
        let more: usize = object
            .faces
            .iter()
            .map(|f| f.vertices.len().saturating_sub(2))
            .sum();
        match items.last_mut() {
            Some(item) if triangles <= STATIC_ITEM_TRIANGLES => {
                item.faces.append(&mut object.faces);
                item.corner_normals.append(&mut object.corner_normals);
                triangles += more;
            }
            _ => {
                object.static_mesh = true;
                items.push(object);
                triangles = more;
            }
        }
    }
    items
}

/// Where each pass starts within the "reading points and polygons" step
/// (`READING_CONTENTS` to `BUILDING_MESHES`), timed on the import_steps.rs
/// OBJ: checking and counting 9%, points 12%, polygons 40%, sorting them
/// into meshes 39%.
const PASS_COUNT: f32 = 0.;
const PASS_POINTS: f32 = 0.09;
const PASS_POLYGONS: f32 = 0.21;
const PASS_SPLIT: f32 = 0.61;

/// [`read_watched`], cutting the text into pieces of about `piece_bytes` (tests
/// use tiny pieces so small files cross many piece borders). With
/// `normals` off the `vn` lines are still read and checked (a file reads
/// or fails the same either way) but no polygon corner keeps one.
#[cfg(test)]
pub(super) fn read_in_pieces(
    bytes: &[u8],
    stem: &str,
    items: ObjItems,
    normals: bool,
    notes: &mut Vec<String>,
    piece_bytes: usize,
    steps: Steps,
) -> Result<Vec<RawMesh>> {
    Ok(read_pieces(bytes, stem, items, normals, notes, piece_bytes, steps)?.0)
}

/// The material statements [`read_in_pieces`] notes with `piece_bytes`.
#[cfg(test)]
pub(super) fn statements_in_pieces(bytes: &[u8], piece_bytes: usize) -> Result<MaterialStatements> {
    let items = ObjItems::Meshes { groups: false };
    let mut notes = Vec::new();
    Ok(read_pieces(
        bytes,
        "t",
        items,
        true,
        &mut notes,
        piece_bytes,
        Steps::none(),
    )?
    .1)
}

/// [`read_in_pieces`], also returning the file's material statements.
fn read_pieces(
    bytes: &[u8],
    stem: &str,
    items: ObjItems,
    normals: bool,
    notes: &mut Vec<String>,
    piece_bytes: usize,
    steps: Steps,
) -> Result<(Vec<RawMesh>, MaterialStatements)> {
    let pass =
        |share: f32, text: &str| steps.within(READING_CONTENTS, BUILDING_MESHES, share, text);
    pass(PASS_COUNT, "Reading points and polygons")?;
    // Each piece is checked as UTF-8 and has its continuations joined on
    // its own core (one pass over a 4 GB file took seconds on one core).
    let texts: Vec<Cow<'_, str>> = cut_at_line_ends(bytes, piece_bytes)
        .into_par_iter()
        .map(|piece| join_continuations(String::from_utf8_lossy(piece)))
        .collect();
    let pieces: Vec<&str> = texts.iter().map(|t| t.as_ref()).collect();
    let counts: Vec<PieceCounts> = pieces.par_iter().map(|p| count_piece(p)).collect();
    let statements = material_statements(&counts);
    // OI-10: only Import Groups as Separate Meshes splits on `g`; with it
    // off a file of groups and no objects is one mesh.
    let split_on_groups = items == ObjItems::Meshes { groups: true };
    let starts = piece_starts(&counts);
    pass(PASS_POINTS, "Reading points")?;
    let (lists, point_error) = read_points(&pieces, &counts, &starts);
    pass(PASS_POLYGONS, "Reading polygons")?;
    let read: Vec<std::result::Result<ObjFaces, LineError>> = pieces
        .par_iter()
        .zip(&starts)
        .map(|(piece, start)| read_polygons(piece, start, &lists, normals))
        .collect();
    let first_error = read
        .iter()
        .filter_map(|r| r.as_ref().err())
        .chain(point_error.as_ref())
        .min_by_key(|e| e.line);
    if let Some(e) = first_error {
        return Err(format!("OBJ line {}: {}", e.line, e.message));
    }
    // One list in file order, a piece's whole block at a time (moving 48M
    // polygons one by one took seconds; a parallel join kept a second copy
    // of them all).
    let polygons = counts.iter().map(|c| c.polygons).sum();
    let mut faces = Vec::with_capacity(polygons);
    // Per-polygon normals only when the file has `vn` lines (most scans
    // don't): an empty list costs nothing.
    let read: Vec<ObjFaces> = read.into_iter().map(|r| r.unwrap_or_default()).collect();
    // One flat list, a normal per polygon corner (12 bytes each), moved a
    // piece's block at a time. A list per polygon here cost seconds on a
    // 47M-triangle file: every later pass moved it polygon by polygon.
    let mut corner_normals = Vec::with_capacity(read.iter().map(|(_, n)| n.len()).sum());
    for (mut piece, piece_normals) in read {
        faces.append(&mut piece);
        corner_normals.extend_from_slice(&piece_normals);
    }
    pass(PASS_SPLIT, "Sorting polygons into meshes")?;
    let cuts = mesh_cuts(&counts, &starts, stem, split_on_groups);
    let meshes = split_into_meshes(faces, corner_normals, &cuts);
    #[cfg(test)]
    let meshes = match items {
        ObjItems::Static => pack_static(meshes),
        ObjItems::Meshes { .. } => meshes,
    };
    let lines_skipped: usize = counts.iter().map(|c| c.lines_and_points).sum();
    if lines_skipped > 0 {
        notes.push(format!("Skipped {lines_skipped} OBJ line/point element(s)"));
    }
    let mut tables = PointTables::new(lists.positions.len());
    let meshes = meshes
        .into_iter()
        .map(|m| tables.localize(m, &lists.positions))
        .collect();
    Ok((meshes, statements))
}

/// Join "\" continuations so every statement is one logical line. Files
/// rarely have any, so the text is only copied when they do.
fn join_continuations(text: Cow<'_, str>) -> Cow<'_, str> {
    if text.contains("\\\n") || text.contains("\\\r\n") {
        Cow::Owned(text.replace("\\\r\n", " ").replace("\\\n", " "))
    } else {
        text
    }
}

/// `bytes` in pieces of about `size` bytes, each ending just after a line
/// end (or at the end), so every line lies in one piece and `str::lines`
/// over the pieces gives the same lines as over the whole. A line end that
/// a `\` continues is never a cut, so a continued statement stays in one
/// piece. Cutting at `\n` can't split a UTF-8 character (no multi-byte
/// character contains that byte), so checking each piece on its own
/// gives the same text as checking the whole.
fn cut_at_line_ends(bytes: &[u8], size: usize) -> Vec<&[u8]> {
    let mut pieces = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let mut end = rest.len().min(size);
        loop {
            match rest[end..].iter().position(|&b| b == b'\n') {
                None => {
                    end = rest.len();
                    break;
                }
                Some(i) => {
                    end += i + 1;
                    if !continued(&rest[..end]) {
                        break;
                    }
                }
            }
        }
        let (piece, after) = rest.split_at(end);
        pieces.push(piece);
        rest = after;
    }
    pieces
}

/// Whether `text`, which ends in a line end, ends in a `\` continuation
/// (`\\\n` or `\\\r\n`, the two forms `join_continuations` joins).
fn continued(text: &[u8]) -> bool {
    text.ends_with(b"\\\n") || text.ends_with(b"\\\r\n")
}

/// A statement that changes what the polygons after it belong to.
#[derive(Clone, Debug)]
enum StateChange {
    /// `o` (true) or `g` (false), with its name.
    Group(bool, String),
    Material(String),
    Smooth(bool),
}

/// What one piece of text holds (pass 1).
#[derive(Default)]
struct PieceCounts {
    lines: usize,
    points: usize,
    texcoords: usize,
    normals: usize,
    polygons: usize,
    lines_and_points: usize,
    /// Each state change with the number of this piece's polygons before it.
    changes: Vec<(usize, StateChange)>,
    /// The text after each `mtllib`, in order.
    libraries: Vec<String>,
}

/// Every piece's `mtllib` lines, each once, in file order, and the
/// `usemtl` names that polygons use.
fn material_statements(counts: &[PieceCounts]) -> MaterialStatements {
    let mut out = MaterialStatements::default();
    for library in counts.iter().flat_map(|c| &c.libraries) {
        if !out.libraries.contains(library) {
            out.libraries.push(library.clone());
        }
    }
    out.materials = used_materials(counts);
    out
}

/// The `usemtl` names with at least one polygon read under them, each once,
/// in first-use order, from the counted state changes alone (no pass over
/// the polygons). A name switched away from before any polygon is left out,
/// as is the default material.
fn used_materials(counts: &[PieceCounts]) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut confirm = |name: &str| {
        if !crate::material::is_default_name(name) && seen.insert(name.to_owned()) {
            used.push(name.to_owned());
        }
    };
    let mut current = String::new();
    for c in counts {
        // Polygons of this piece read before the current name took over.
        let mut since = 0;
        for (before, change) in &c.changes {
            if let StateChange::Material(name) = change {
                if *before > since {
                    confirm(&current);
                }
                current.clone_from(name);
                since = *before;
            }
        }
        if c.polygons > since {
            confirm(&current);
        }
    }
    used
}

/// A line with its comment cut off and trimmed, and its first word.
fn statement(line: &str) -> (&str, Option<&str>) {
    let line = line.split('#').next().unwrap_or("").trim();
    (line, line.split_whitespace().next())
}

fn count_piece(piece: &str) -> PieceCounts {
    let mut c = PieceCounts::default();
    for raw in piece.lines() {
        c.lines += 1;
        let (line, Some(keyword)) = statement(raw) else {
            continue;
        };
        let change = match keyword {
            "v" => {
                c.points += 1;
                continue;
            }
            "vt" => {
                c.texcoords += 1;
                continue;
            }
            "vn" => {
                c.normals += 1;
                continue;
            }
            "f" | "fo" => {
                c.polygons += 1;
                continue;
            }
            "l" | "p" => {
                c.lines_and_points += 1;
                continue;
            }
            "o" | "g" => {
                StateChange::Group(keyword == "o", line[keyword.len()..].trim().to_owned())
            }
            "usemtl" => StateChange::Material(line["usemtl".len()..].trim().to_owned()),
            "mtllib" => {
                c.libraries.push(line["mtllib".len()..].trim().to_owned());
                continue;
            }
            "s" => StateChange::Smooth(smooth_word(line.split_whitespace().nth(1))),
            _ => continue,
        };
        c.changes.push((c.polygons, change));
    }
    c
}

fn smooth_word(word: Option<&str>) -> bool {
    !matches!(word, Some("off") | Some("0") | None)
}

/// Where a piece starts in the whole file: its first line's number and how
/// many points, texture coordinates and polygons come before it, plus the
/// material and smooth state the statements before it left.
#[derive(Clone, Default)]
struct PieceStart {
    line: usize,
    points: usize,
    texcoords: usize,
    normals: usize,
    polygons: usize,
    material: String,
    smooth: bool,
}

fn piece_starts(counts: &[PieceCounts]) -> Vec<PieceStart> {
    let mut at = PieceStart::default();
    let mut starts = Vec::with_capacity(counts.len());
    for c in counts {
        starts.push(at.clone());
        at.line += c.lines;
        at.points += c.points;
        at.texcoords += c.texcoords;
        at.normals += c.normals;
        at.polygons += c.polygons;
        for (_, change) in &c.changes {
            match change {
                StateChange::Material(m) => at.material.clone_from(m),
                StateChange::Smooth(s) => at.smooth = *s,
                StateChange::Group(..) => {}
            }
        }
    }
    starts
}

/// An error on a line (1-based, in the whole file).
#[derive(Debug)]
struct LineError {
    line: usize,
    message: String,
}

/// The file-wide lists pass 2 fills.
#[derive(Default)]
struct FileLists {
    positions: Vec<DVec3>,
    texcoords: Vec<DVec2>,
    normals: Vec<DVec3>,
}

/// One piece's share of the [`FileLists`].
struct PieceLists<'a> {
    positions: &'a mut [DVec3],
    texcoords: &'a mut [DVec2],
    normals: &'a mut [DVec3],
}

/// Pass 2: every `v`, `vt` and `vn` line, read on every core straight
/// into the file-wide lists, and the first error among them.
fn read_points(
    pieces: &[&str],
    counts: &[PieceCounts],
    starts: &[PieceStart],
) -> (FileLists, Option<LineError>) {
    let total = |f: fn(&PieceCounts) -> usize| counts.iter().map(f).sum::<usize>();
    let mut lists = FileLists {
        positions: vec![DVec3::ZERO; total(|c| c.points)],
        texcoords: vec![DVec2::ZERO; total(|c| c.texcoords)],
        normals: vec![DVec3::ZERO; total(|c| c.normals)],
    };
    let mut jobs = Vec::with_capacity(pieces.len());
    let (mut p_rest, mut t_rest, mut n_rest) = (
        lists.positions.as_mut_slice(),
        lists.texcoords.as_mut_slice(),
        lists.normals.as_mut_slice(),
    );
    for ((piece, c), start) in pieces.iter().zip(counts).zip(starts) {
        let (positions, p_after) = p_rest.split_at_mut(c.points);
        let (texcoords, t_after) = t_rest.split_at_mut(c.texcoords);
        let (normals, n_after) = n_rest.split_at_mut(c.normals);
        let own = PieceLists {
            positions,
            texcoords,
            normals,
        };
        jobs.push((*piece, start.line, own));
        (p_rest, t_rest, n_rest) = (p_after, t_after, n_after);
    }
    let error = jobs
        .into_par_iter()
        .filter_map(|(piece, first_line, own)| read_piece_points(piece, first_line, own).err())
        .min_by_key(|e| e.line);
    (lists, error)
}

fn read_piece_points(
    piece: &str,
    first_line: usize,
    lists: PieceLists<'_>,
) -> std::result::Result<(), LineError> {
    let PieceLists {
        positions,
        texcoords,
        normals,
    } = lists;
    let (mut p, mut t, mut n) = (0, 0, 0);
    for (number, raw) in piece.lines().enumerate() {
        let (line, Some(keyword)) = statement(raw) else {
            continue;
        };
        let at = |message: String| LineError {
            line: first_line + number + 1,
            message,
        };
        let mut words = line.split_whitespace().skip(1);
        match keyword {
            "v" => {
                positions[p] = parse_vec3(&mut words).map_err(at)?;
                p += 1;
            }
            "vt" => {
                let u = parse_f64(words.next()).map_err(at)?;
                let v = words
                    .next()
                    .map_or(Ok(0.0), |w| parse_f64(Some(w)))
                    .map_err(at)?;
                texcoords[t] = DVec2::new(u, v);
                t += 1;
            }
            "vn" => {
                normals[n] = parse_vec3(&mut words).map_err(at)?;
                n += 1;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Pass 3: one piece's polygons, with file-wide point numbers. `lists`
/// are the whole file's (pass 2 has filled them); `keep_normals` is
/// Import Normals.
fn read_polygons(
    piece: &str,
    start: &PieceStart,
    lists: &FileLists,
    keep_normals: bool,
) -> std::result::Result<ObjFaces, LineError> {
    let mut faces = Vec::new();
    // Per-corner normals only when the file has `vn` lines (most scans
    // don't) and Import Normals is on: an empty list costs nothing.
    let mut corner_normals = (keep_normals && !lists.normals.is_empty()).then(Vec::new);
    let (mut points, mut uvs, mut normals) = (start.points, start.texcoords, start.normals);
    let mut material = start.material.clone();
    let mut smooth = start.smooth;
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
                let face = RawFace {
                    material: material.clone(),
                    smooth,
                    ..Default::default()
                };
                let seen = Seen {
                    points,
                    texcoords: &lists.texcoords[..uvs],
                    normals: &lists.normals[..normals],
                };
                let face = read_polygon(face, words, seen, corner_normals.as_mut()).map_err(
                    |message| LineError {
                        line: start.line + number + 1,
                        message,
                    },
                )?;
                faces.push(face);
            }
            "usemtl" => material = line["usemtl".len()..].trim().to_owned(),
            "s" => smooth = smooth_word(words.next()),
            _ => {}
        }
    }
    Ok((faces, corner_normals.unwrap_or_default()))
}

/// What an `f` line can refer to: the points, texture coordinates and
/// normals read before it (OBJ indices count back from the latest).
struct Seen<'a> {
    points: usize,
    texcoords: &'a [DVec2],
    normals: &'a [DVec3],
}

/// A piece's polygons as read and, when the file has `vn` lines, the
/// normal of each of their corners in order (absent where a corner names
/// none): `RawMesh::corner_normals`.
type ObjFaces = (Vec<RawFace>, Vec<CornerNormal>);

/// One `f` line's corners: `point[/texcoord[/normal]]` each. The polygon
/// keeps UVs only when every corner names one; normals per corner
/// (OI-14..20), as written.
fn read_polygon<'a>(
    mut face: RawFace,
    corners: impl Iterator<Item = &'a str>,
    seen: Seen<'_>,
    mut normals: Option<&mut Vec<CornerNormal>>,
) -> std::result::Result<RawFace, String> {
    let mut uv = Vec::new();
    let mut all_uv = true;
    let optional = |part: Option<&str>, count: usize| match part {
        Some(s) if !s.is_empty() => resolve(Some(s), count).map(Some),
        _ => Ok(None),
    };
    for corner in corners {
        let mut parts = corner.split('/');
        let p = resolve(parts.next(), seen.points)?;
        let t = optional(parts.next(), seen.texcoords.len())?;
        let n = optional(parts.next(), seen.normals.len())?;
        // File-wide index for now; `localize` renumbers per item.
        face.vertices.push(p as u32);
        match t {
            Some(t) => uv.push(seen.texcoords[t]),
            None => all_uv = false,
        }
        if let Some(normals) = normals.as_mut() {
            normals.push(n.map(|n| seen.normals[n]).into());
        }
    }
    if all_uv && !uv.is_empty() {
        face.uv = Some(uv);
    }
    Ok(face)
}

/// Where each mesh starts in the file's polygon list, and its name: a mesh
/// starts at each `o` (each `g` too when splitting on groups) and takes
/// its name, the first one the file's.
fn mesh_cuts(
    counts: &[PieceCounts],
    starts: &[PieceStart],
    stem: &str,
    split_on_groups: bool,
) -> Vec<(usize, String)> {
    let named = |name: &str| if name.is_empty() { stem } else { name }.to_owned();
    let mut cuts = vec![(0usize, stem.to_owned())];
    for (c, start) in counts.iter().zip(starts) {
        for (before, change) in &c.changes {
            if let StateChange::Group(is_object, name) = change
                && (*is_object || split_on_groups)
            {
                cuts.push((start.polygons + before, named(name)));
            }
        }
    }
    cuts
}

/// The polygons (and their corners' normals, when the file has any), in
/// file order, cut into one mesh per object (or group) at `cuts`; meshes
/// without polygons are left out.
fn split_into_meshes(
    mut faces: Vec<RawFace>,
    mut normals: Vec<CornerNormal>,
    cuts: &[(usize, String)],
) -> Vec<RawMesh> {
    // Cut from the back, so each polygon is moved at most once more and a
    // file of one object isn't moved at all.
    let mut meshes = Vec::new();
    for (from, name) in cuts.iter().rev() {
        let mesh_faces = faces.split_off(*from);
        let corner_normals = if normals.is_empty() {
            Vec::new()
        } else {
            let corners: usize = mesh_faces.par_iter().map(|f| f.vertices.len()).sum();
            normals.split_off(normals.len() - corners)
        };
        if !mesh_faces.is_empty() {
            meshes.push(RawMesh {
                name: name.clone(),
                faces: mesh_faces,
                corner_normals,
                ..Default::default()
            });
        }
    }
    meshes.reverse();
    meshes
}

/// File-sized tables `localize` reuses for every item, so a file of many
/// objects doesn't pay for one each.
struct PointTables {
    /// The last item (counted from 1) seen using each of the file's points.
    seen_by: Vec<std::sync::atomic::AtomicU32>,
    /// Each point's number in the item being renumbered.
    local: Vec<u32>,
    /// Items localized so far.
    items: u32,
}

impl PointTables {
    fn new(points: usize) -> Self {
        Self {
            seen_by: (0..points).map(|_| 0.into()).collect(),
            local: vec![0; points],
            items: 0,
        }
    }

    /// Give an item only the points its polygons use, kept in file order.
    /// Each point is marked once, so only the item's distinct points are
    /// sorted (sorting every corner's point took a scan seconds).
    fn localize(&mut self, mut mesh: RawMesh, positions: &[DVec3]) -> RawMesh {
        use std::sync::atomic::Ordering;
        self.items += 1;
        let item = self.items;
        let seen_by = &self.seen_by;
        let mut used: Vec<u32> = mesh
            .faces
            .par_iter()
            .fold(Vec::new, |mut found, f| {
                for &v in &f.vertices {
                    if seen_by[v as usize].swap(item, Ordering::Relaxed) != item {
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
        renumber(&mut mesh, |v| local[v as usize]);
        mesh.points = used.iter().map(|&p| positions[p as usize]).collect();
        mesh
    }
}

fn renumber(mesh: &mut RawMesh, local: impl Fn(u32) -> u32 + Sync) {
    mesh.faces.par_iter_mut().for_each(|f| {
        for v in &mut f.vertices {
            *v = local(*v);
        }
    });
}

fn parse_f64(word: Option<&str>) -> std::result::Result<f64, String> {
    let w = word.ok_or("missing number")?;
    let v: f64 = w.parse().map_err(|_| format!("'{w}' is not a number"))?;
    if !v.is_finite() {
        return Err(format!("'{w}' is not finite"));
    }
    Ok(v)
}

fn parse_vec3<'a>(words: &mut impl Iterator<Item = &'a str>) -> std::result::Result<DVec3, String> {
    Ok(DVec3::new(
        parse_f64(words.next())?,
        parse_f64(words.next())?,
        parse_f64(words.next())?,
    ))
}

/// OBJ indices are 1-based; negative ones count back from the latest entry.
fn resolve(word: Option<&str>, count: usize) -> std::result::Result<usize, String> {
    let w = word.filter(|w| !w.is_empty()).ok_or("missing index")?;
    let i: i64 = w.parse().map_err(|_| format!("'{w}' is not an index"))?;
    let resolved = if i > 0 { i - 1 } else { count as i64 + i };
    if i == 0 || resolved < 0 || resolved as usize >= count {
        return Err(format!("index {i} is out of range"));
    }
    Ok(resolved as usize)
}
