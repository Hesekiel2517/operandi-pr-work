//! The OBJ reader that reads in pieces on every core (`obj_read.rs`)
//! against the one-line-at-a-time reader it replaced (kept below as the
//! reference): the same meshes, notes and first error, whatever the
//! piece size.
use super::import_steps::Steps;
use super::obj_read::{ObjItems, read_in_pieces};
use super::{RawFace, RawMesh};
use crate::Result;
use glam::{DVec2, DVec3};
use std::collections::{BTreeSet, HashMap};

/// Piece sizes that put piece borders everywhere in the small files below
/// (1 byte is a piece per line).
const PIECE_SIZES: [usize; 6] = [1, 3, 7, 16, 64, 1 << 20];

/// Both readers on `text`, in both group modes, at every piece size.
fn same_as_line_by_line(text: &str) {
    for groups in [false, true] {
        let mut old_notes = Vec::new();
        let old = read_line_by_line(text.as_bytes(), "stem", groups, &mut old_notes);
        let old = format!("{:?}", old.map(|m| format!("{m:?}")));
        for size in PIECE_SIZES {
            let mut notes = Vec::new();
            let new = read_in_pieces(
                text.as_bytes(),
                "stem",
                ObjItems::Meshes { groups },
                true,
                &mut notes,
                size,
                Steps::none(),
            );
            let new = format!("{:?}", new.map(|m| format!("{m:?}")));
            assert_eq!(new, old, "groups={groups} piece={size} text:\n{text}");
            assert_eq!(notes, old_notes, "notes, groups={groups} piece={size}");
        }
    }
}

/// Text that isn't valid UTF-8 reads the same (each piece is checked on
/// its own; a cut at a line end can't split a character).
#[test]
fn obj_pieces_read_broken_utf8_the_same() {
    let text: &[u8] =
        b"o caf\xc3\xa9\nv 0 0 0\nv 1 0 0\nv 0 1 0\no bad\xff\xfe\nf 1 2 3\ng cut\xe2\x82\nf 3 2 1\n";
    for groups in [false, true] {
        let mut old_notes = Vec::new();
        let old = read_line_by_line(text, "stem", groups, &mut old_notes);
        let old = format!("{:?}", old.map(|m| format!("{m:?}")));
        for size in PIECE_SIZES {
            let mut notes = Vec::new();
            let new = read_in_pieces(
                text,
                "stem",
                ObjItems::Meshes { groups },
                true,
                &mut notes,
                size,
                Steps::none(),
            );
            let new = format!("{:?}", new.map(|m| format!("{m:?}")));
            assert_eq!(new, old, "groups={groups} piece={size}");
            assert_eq!(notes, old_notes, "notes, groups={groups} piece={size}");
        }
    }
}

/// OI-10's cases: which items each file gives with Import Groups as
/// Separate Meshes off and on (name, polygons).
#[test]
fn oi_10_groups_split_only_with_the_option_on() {
    const TRI: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\n";
    let items = |body: &str, groups: bool| -> Vec<(String, usize)> {
        let text = format!("{TRI}{body}");
        read_in_pieces(
            text.as_bytes(),
            "file",
            ObjItems::Meshes { groups },
            true,
            &mut Vec::new(),
            1 << 20,
            Steps::none(),
        )
        .unwrap()
        .into_iter()
        .map(|m| (m.name, m.faces.len()))
        .collect()
    };
    let named = |list: &[(&str, usize)]| -> Vec<(String, usize)> {
        list.iter().map(|(n, c)| (n.to_string(), *c)).collect()
    };
    let f = "f 1 2 3\n";
    // `g A`, `g B` with no `o`: one mesh off (the change from before), A and B on.
    let groups_only = format!("g A\n{f}g B\n{f}");
    assert_eq!(items(&groups_only, false), named(&[("file", 2)]));
    assert_eq!(items(&groups_only, true), named(&[("A", 1), ("B", 1)]));
    // `o X`, `o Y`: X and Y either way.
    let objects = format!("o X\n{f}o Y\n{f}");
    assert_eq!(items(&objects, false), named(&[("X", 1), ("Y", 1)]));
    assert_eq!(items(&objects, true), named(&[("X", 1), ("Y", 1)]));
    // `o X` {g A, g B}, `o Y`: X (2) and Y off; A, B and Y on.
    let mixed = format!("o X\ng A\n{f}g B\n{f}o Y\n{f}");
    assert_eq!(items(&mixed, false), named(&[("X", 2), ("Y", 1)]));
    assert_eq!(items(&mixed, true), named(&[("A", 1), ("B", 1), ("Y", 1)]));
    // `o X` {g A, g B}, `o Y` {g C}: X and Y off; A, B and C on.
    let nested = format!("o X\ng A\n{f}g B\n{f}o Y\ng C\n{f}");
    assert_eq!(items(&nested, false), named(&[("X", 2), ("Y", 1)]));
    assert_eq!(items(&nested, true), named(&[("A", 1), ("B", 1), ("C", 1)]));
    // Neither `o` nor `g`: one mesh either way.
    let plain = format!("{f}{f}");
    assert_eq!(items(&plain, false), named(&[("file", 2)]));
    assert_eq!(items(&plain, true), named(&[("file", 2)]));
    // The current material carries across a split.
    let material = format!("usemtl red\ng A\n{f}g B\n{f}");
    let meshes = read_in_pieces(
        format!("{TRI}{material}").as_bytes(),
        "file",
        ObjItems::Meshes { groups: true },
        true,
        &mut Vec::new(),
        1 << 20,
        Steps::none(),
    )
    .unwrap();
    assert!(meshes.iter().all(|m| m.faces[0].material == "red"));
}

#[test]
fn obj_pieces_read_common_files_the_same() {
    for text in [
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
        "v 0 0 0\r\nv 1 0 0\r\nv 0 1 0\r\nf 1 2 3",
        "# comment\nv 0 0 0 # trailing\nv 1 0 0\nv 0 1 0\nv 1 1 0\nf 1 2 4 3\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\nv 5 5 5\nf -4 -1 -2\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nf 1/1/1 2/2/1 3/3/1\nf 1//1 2//1 3//1\nf 1/1 2 3/3\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0.5\nf 1/-1 2/-1 3/-1\n",
        "v 0 0 0\nv 1 0 0 \\\n\nv 0 1 0\nf 1 2 \\\n 3\n",
        "v 0 0 0\r\nv 1 0 0\r\nv 0 1 \\\r\n0\r\nf 1 2 3\r\n",
        "v 0 0 0\nv 1 \\\n0 \\\n0\nv 0 1 0\nf 1 \\\n\\\n2 3\n",
        "g a\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\ng b\nv 1 1 0\nf 2 4 3\ng\nf 1 2 4\n",
        "o first\ng a\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\ng b\nf 3 2 1\no second\nv 1 1 1\nf 2 3 4\no\nf 1 3 4\n",
        "o empty\no full\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\no\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl red\nf 1 2 3\ns 1\nusemtl blue thing\nf 3 2 1\ns off\nf 1 3 2\ns 0\nusemtl\nf 2 1 3\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nl 1 2\np 3\nf 1 2 3\nf\nfo 1 2 3\n",
        "o\tnot_an_object_line\nv 0 0 0\nv 1 0 0\nv 0 1 0\ng g1\nf 1 2 3\ng g2\nf 1 3 2\n",
        "  v 0 0 0\n\tv 1 0 0\nv 0 1 0\n   f 1 2 3   \n\n\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 9 9 9\nv 8 8 8\no a\nf 4 5 1\no b\nf 3 2 1\n",
        "mtllib x.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\ncstype bezier\nf 1 2 3\n",
        "\u{feff}v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
    ] {
        same_as_line_by_line(text);
    }
}

#[test]
fn obj_pieces_report_the_first_error_the_same() {
    for text in [
        "v 0 0 0\nf 1 2 3\n",
        "v 0 0\nf 1 2 3\n",
        "v 0 0 x\n",
        "v 0 0 inf\n",
        "vt\n",
        "vt 0 nan\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 1 2\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 -4\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1/2 2/1 3/1\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 a\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 4\nv 1 1 1\nf 1 2 4\n",
        // A face error before a point error, and the other way round.
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\nv x 0 0\n",
        "v 0 0 0\nv 1 0 0\nv x 0 0\nf 1 2 9\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nf 1/1 2/2 3/1\nvt q\n",
        "v 0 0 0\n",
        "",
        "# nothing\n\n",
        "v 0 0 0\nv 1 0 0\nl 1 2\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3/\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3//\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 /3\n",
    ] {
        same_as_line_by_line(text);
    }
}

/// Seeded random files of objects, groups, materials, smooth groups,
/// texture coordinates and negative indices, a few with a broken line.
#[test]
fn obj_pieces_read_random_files_the_same() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for _ in 0..60 {
        let mut text = String::new();
        let (mut points, mut uvs, mut normals) = (0u64, 0u64, 0u64);
        for _ in 0..(20 + next(60)) {
            match next(13) {
                0..=3 => {
                    points += 1;
                    text += &format!("v {} {} {}\n", next(9), next(9), next(9));
                }
                4 => {
                    uvs += 1;
                    text += &format!("vt 0.{} 0.{}\n", next(9), next(9));
                }
                11 => {
                    normals += 1;
                    text += &format!("vn 0.{} 1 0.{}\n", next(9), next(9));
                }
                5..=7 if points >= 3 => {
                    let corner = |next: &mut dyn FnMut(u64) -> u64| {
                        let p = if next(4) == 0 {
                            format!("-{}", 1 + next(points))
                        } else {
                            format!("{}", 1 + next(points))
                        };
                        let uv = if uvs > 0 && next(2) == 0 {
                            format!("{}", 1 + next(uvs))
                        } else {
                            String::new()
                        };
                        if normals > 0 && next(2) == 0 {
                            format!("{p}/{uv}/{}", 1 + next(normals))
                        } else if uv.is_empty() {
                            p
                        } else {
                            format!("{p}/{uv}")
                        }
                    };
                    let n = 3 + next(3);
                    let corners: Vec<String> = (0..n).map(|_| corner(&mut next)).collect();
                    text += &format!("f {}\n", corners.join(" "));
                }
                8 => text += &format!("o obj{}\n", next(4)),
                9 => text += &format!("g grp{}\n", next(4)),
                10 => text += &format!("usemtl m{}\n", next(3)),
                _ => text += if next(2) == 0 { "s 1\n" } else { "s off\n" },
            }
        }
        if next(5) == 0 {
            text += "f 1 2 999999\n";
        }
        same_as_line_by_line(&text);
    }
}

/// Opt-in timing of a whole OBJ import (reading, cleaning, checks):
/// `OPERANDI_OBJ_PROBE=<file.obj> cargo test --release -p operandi-core
/// --lib obj_import_probe -- --ignored --nocapture`.
#[test]
#[ignore = "opt-in timing (OPERANDI_OBJ_PROBE)"]
fn obj_import_probe() {
    let Some(path) = std::env::var_os("OPERANDI_OBJ_PROBE") else {
        println!("OPERANDI_OBJ_PROBE not set");
        return;
    };
    let t = std::time::Instant::now();
    let imported = super::import(std::path::Path::new(&path)).expect("imports");
    let (points, polygons) = imported.scene.items.iter().fold((0, 0), |(p, f), i| {
        (p + i.mesh.vertices.len(), f + i.mesh.faces.len())
    });
    println!(
        "OBJ import {:.2} s: {points} points, {polygons} polygons, {} threads",
        t.elapsed().as_secs_f64(),
        rayon::current_num_threads()
    );
}

// The reader `obj_read.rs` replaced, the reference above (unchanged but
// for OI-10's grouping rule and #540's normals).

fn read_line_by_line(
    bytes: &[u8],
    stem: &str,
    groups_as_meshes: bool,
    notes: &mut Vec<String>,
) -> Result<Vec<RawMesh>> {
    let text = String::from_utf8_lossy(bytes);
    // Join "\" continuations so every statement is one logical line.
    let text = text.replace("\\\r\n", " ").replace("\\\n", " ");
    // OI-10 (2026-12-04): only Import Groups as Separate Meshes splits on
    // `g`; before, a file without objects split on its groups too.
    let split_on_groups = groups_as_meshes;
    let mut positions: Vec<DVec3> = Vec::new();
    let mut texcoords: Vec<DVec2> = Vec::new();
    let mut normals: Vec<DVec3> = Vec::new();
    let mut meshes: Vec<RawMesh> = Vec::new();
    let mut current = RawMesh {
        name: stem.into(),
        ..Default::default()
    };
    let mut material = String::new();
    let mut smooth = false;
    let mut lines_skipped = 0usize;
    for (number, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        let mut words = line.split_whitespace();
        let Some(keyword) = words.next() else {
            continue;
        };
        let at = |e: String| format!("OBJ line {}: {e}", number + 1);
        match keyword {
            "v" => positions.push(parse_vec3(&mut words).map_err(at)?),
            "vt" => {
                let u = parse_f64(words.next()).map_err(at)?;
                let v = words
                    .next()
                    .map_or(Ok(0.0), |w| parse_f64(Some(w)))
                    .map_err(at)?;
                texcoords.push(DVec2::new(u, v));
            }
            "vn" => normals.push(parse_vec3(&mut words).map_err(at)?),
            "f" | "fo" => {
                let mut face = RawFace {
                    material: material.clone(),
                    smooth,
                    ..Default::default()
                };
                let mut uv = Vec::new();
                let mut all_uv = true;
                let mut normal = Vec::new();
                for corner in words {
                    let mut parts = corner.split('/');
                    let p = resolve(parts.next(), positions.len()).map_err(at)?;
                    let t = match parts.next() {
                        Some(s) if !s.is_empty() => {
                            Some(resolve(Some(s), texcoords.len()).map_err(at)?)
                        }
                        _ => None,
                    };
                    let n = match parts.next() {
                        Some(s) if !s.is_empty() => {
                            Some(resolve(Some(s), normals.len()).map_err(at)?)
                        }
                        _ => None,
                    };
                    normal.push(n.map(|n| normals[n]));
                    // File-wide index for now; `localize` renumbers per item.
                    face.vertices.push(p as u32);
                    match t {
                        Some(t) => uv.push(texcoords[t]),
                        None => all_uv = false,
                    }
                }
                if all_uv && !uv.is_empty() {
                    face.uv = Some(uv);
                }
                current.faces.push(face);
                current
                    .corner_normals
                    .extend(normal.into_iter().map(crate::CornerNormal::from));
            }
            "o" | "g" => {
                if keyword == "o" || split_on_groups {
                    let name = line[keyword.len()..].trim();
                    let finished = std::mem::take(&mut current);
                    if !finished.faces.is_empty() {
                        meshes.push(localize(finished, &positions));
                    }
                    current.name = if name.is_empty() {
                        stem.into()
                    } else {
                        name.into()
                    };
                }
            }
            "usemtl" => material = line["usemtl".len()..].trim().to_owned(),
            "s" => smooth = !matches!(words.next(), Some("off") | Some("0") | None),
            "l" | "p" => lines_skipped += 1,
            // Materials libraries, curves and unknown statements
            // carry nothing Operandi stores.
            _ => {}
        }
    }
    if !current.faces.is_empty() {
        meshes.push(localize(current, &positions));
    }
    if lines_skipped > 0 {
        notes.push(format!("Skipped {lines_skipped} OBJ line/point element(s)"));
    }
    // Per-polygon normals are kept only when the file has `vn` lines.
    if normals.is_empty() {
        for m in &mut meshes {
            m.corner_normals.clear();
        }
    }
    Ok(meshes)
}

/// Give an item only the points its polygons use, kept in file order.
fn localize(mut mesh: RawMesh, positions: &[DVec3]) -> RawMesh {
    let used: BTreeSet<u32> = mesh
        .faces
        .iter()
        .flat_map(|f| f.vertices.iter().copied())
        .collect();
    let local: HashMap<u32, u32> = used
        .iter()
        .enumerate()
        .map(|(i, &p)| (p, i as u32))
        .collect();
    mesh.points = used.iter().map(|&p| positions[p as usize]).collect();
    for f in &mut mesh.faces {
        for v in &mut f.vertices {
            *v = local[v];
        }
    }
    mesh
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

/// HS-15: with Import as Static Mesh on, whole objects are packed into
/// static items in file order: an object joins the current item until
/// that item holds more than about 10,000 triangles. The spec's cases.
#[test]
fn hs_15_objects_pack_into_static_items() {
    // An object of `triangles` triangles, as quads plus one triangle when
    // the count is odd, all on the file's first four points.
    let object = |name: &str, triangles: usize| {
        let mut text = format!("o {name}\n");
        text.push_str(&"f 1 2 3 4\n".repeat(triangles / 2));
        text.push_str(&"f 1 2 3\n".repeat(triangles % 2));
        text
    };
    let items = |objects: &[(&str, usize)]| -> Vec<(String, usize, bool)> {
        let mut text = String::from("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n");
        for (name, triangles) in objects {
            text.push_str(&object(name, *triangles));
        }
        read_in_pieces(
            text.as_bytes(),
            "file",
            ObjItems::Static,
            true,
            &mut Vec::new(),
            1 << 12,
            Steps::none(),
        )
        .unwrap()
        .into_iter()
        .map(|m| {
            let triangles = m.faces.iter().map(|f| f.vertices.len() - 2).sum();
            (m.name, triangles, m.static_mesh)
        })
        .collect()
    };
    let named = |list: &[(&str, usize)]| -> Vec<(String, usize, bool)> {
        list.iter()
            .map(|(n, t)| (n.to_string(), *t, true))
            .collect()
    };
    assert_eq!(
        items(&[("A", 10_001), ("B", 10_001)]),
        named(&[("A", 20_002)])
    );
    assert_eq!(
        items(&[("A", 10_050), ("B", 10_050)]),
        named(&[("A", 10_050), ("B", 10_050)])
    );
    assert_eq!(
        items(&[("A", 5_000), ("B", 16_000)]),
        named(&[("A", 21_000)])
    );
    // An object is never split, and small ones after a big one start anew.
    assert_eq!(
        items(&[("Big", 40_000), ("s1", 10), ("s2", 10)]),
        named(&[("Big", 40_000), ("s1", 20)])
    );
    // Groups never split a static import, with or without objects.
    let grouped = "v 0 0 0\nv 1 0 0\nv 0 1 0\ng A\nf 1 2 3\ng B\nf 1 2 3\n";
    let read = read_in_pieces(
        grouped.as_bytes(),
        "file",
        ObjItems::Static,
        true,
        &mut Vec::new(),
        1 << 12,
        Steps::none(),
    )
    .unwrap();
    assert_eq!(read.len(), 1);
    assert!(read[0].static_mesh && read[0].faces.len() == 2 && read[0].name == "file");
}
