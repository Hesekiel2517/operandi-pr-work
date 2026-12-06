//! Import as Static Mesh read flat and built straight into packed meshes
//! (`obj_read/flat.rs`) against the route it replaced, a record per
//! polygon built the way every other import is: the same scene, the same
//! notes and the same error, whatever the file holds.
use super::import_steps::Steps;
use super::obj_read::{self, ObjItems, StaticBuilt};
use super::{FileUnit, IoOptions, place_static, scene_from, static_scene_from};
use crate::{Result, Scene};
use rayon::prelude::*;

/// Piece sizes: borders nearly everywhere, and the whole file in one.
const PIECE_SIZES: [usize; 2] = [256, 1 << 20];

type Imported = Result<(Scene, Vec<String>)>;

/// The route before flat.rs.
fn old_route(text: &str, options: &IoOptions, piece: usize) -> Imported {
    let mut notes = Vec::new();
    let mut meshes = obj_read::read_in_pieces(
        text.as_bytes(),
        "stem",
        ObjItems::Static,
        options.obj_import_normals,
        &mut notes,
        piece,
        Steps::none(),
    )?;
    // `import_file`'s unit and up-axis change.
    let (turn, unit) = (options.file_to_scene(), options.obj_import_units);
    if unit != FileUnit::Meters || options.up_axis != 1 {
        for m in &mut meshes {
            m.points
                .par_iter_mut()
                .for_each(|p| *p = turn * (*p * unit.metres()));
        }
    }
    let meshes = super::obj_normals(meshes, options);
    let scene = scene_from(meshes, &mut notes, Steps::none())?;
    Ok((scene, notes))
}

fn new_route(text: &str, options: &IoOptions, piece: usize) -> Imported {
    let mut notes = Vec::new();
    let mut source = obj_read::read_static(
        text.as_bytes(),
        "stem",
        options.obj_import_normals,
        &mut notes,
        piece,
        Steps::none(),
    )?
    .0;
    place_static(&mut source, options);
    let scene = static_scene_from(source, &mut notes, Steps::none())?;
    Ok((scene, notes))
}

/// How many of the file's static items the direct route built, of how many.
fn direct_items(text: &str) -> (usize, usize) {
    let mut source = obj_read::read_static(
        text.as_bytes(),
        "stem",
        true,
        &mut Vec::new(),
        1 << 20,
        Steps::none(),
    )
    .unwrap()
    .0;
    let direct = (0..source.item_count())
        .filter(|&i| matches!(source.build(i, &mut Vec::new()), Ok(StaticBuilt::Slot(_))))
        .count();
    (direct, source.item_count())
}

/// Both routes on `text`: the same scene and notes, or the same error.
fn same_as_before(text: &str, options: &IoOptions, what: &str) {
    for piece in PIECE_SIZES {
        let old = old_route(text, options, piece);
        let new = new_route(text, options, piece);
        match (old, new) {
            (Ok((old, old_notes)), Ok((new, notes))) => {
                assert_eq!(notes, old_notes, "{what}: notes, piece={piece}");
                assert_eq!(new.items.len(), old.items.len(), "{what}: items");
                for (a, b) in new.items.iter().zip(old.items.iter()) {
                    assert_eq!(a.name, b.name, "{what}: item names");
                    assert!(
                        a.mesh == b.mesh,
                        "{what}: mesh of {}, piece={piece}",
                        a.name
                    );
                    assert_eq!(
                        *a.mesh.open(),
                        *b.mesh.open(),
                        "{what}: open mesh of {}",
                        a.name
                    );
                }
                assert!(new == old, "{what}: scenes differ, piece={piece}");
            }
            (Err(old), Err(new)) => assert_eq!(new, old, "{what}: error, piece={piece}"),
            (old, new) => panic!(
                "{what}: one route failed, piece={piece}: old {:?}, new {:?}",
                old.map(|_| ()),
                new.map(|_| ())
            ),
        }
    }
}

/// What a test file holds besides its grid of triangles.
#[derive(Clone, Copy, Default)]
struct Shape {
    /// Cells along each side; two triangles a cell.
    side: u32,
    /// 0: no `vt` lines; 1: every corner has one; 2: some corners lack one.
    uv: u8,
    /// As `uv`, for `vn`.
    normals: u8,
    /// An `o` line every this many rows (0: none).
    object_rows: u32,
    materials: bool,
    /// Triangles naming a point twice (skipped), one on a point nothing
    /// else uses.
    repeats: bool,
    /// A triangle with no area.
    flat: bool,
    /// A third triangle on an edge two already share.
    fan: bool,
    /// A cell left as one quad.
    quad: bool,
    /// One cell in this many is a quad (1: every cell; 0: none).
    quad_cells: u64,
    /// A five-corner polygon over two cells, and a quad with no area.
    ngon: bool,
    /// A quad whose sides cross, which triangulating refuses.
    bowtie: bool,
    /// A triangle wound against its neighbours.
    flip: bool,
}

/// A tiny random source, so the files are the same on every run.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

fn obj_text(shape: Shape, dice: &mut Dice) -> String {
    let n = shape.side;
    // Points 1-5 belong to no grid cell: one nothing uses, four in a line.
    let mut text = String::from("v 9 9 9\nv 100 0 0\nv 101 0 0\nv 102 0 0\nv 103 0 0\n");
    for j in 0..=n {
        for i in 0..=n {
            text += &format!("v {i} {j} 0.{}\n", (i * 7 + j * 3) % 5);
            if shape.uv > 0 {
                text += &format!("vt {} {}\n", i as f64 / n as f64, j as f64 / n as f64);
            }
        }
    }
    if shape.normals > 0 {
        text += "vn 0 0 1\nvn 0 2 0\nvn 0 0 0\nvn 0.6 0 0.8\n";
    }
    let corner = |p: u32, dice: &mut Dice| {
        // The grid point's own `vt` (they are written in step).
        let uv = match shape.uv {
            _ if p < 6 => None,
            0 => None,
            1 => Some(p - 5),
            _ => (dice.roll(40) != 0).then_some(p - 5),
        };
        let normal = match shape.normals {
            0 => None,
            1 => Some(1 + dice.roll(4)),
            _ => (dice.roll(3) != 0).then(|| 1 + dice.roll(4)),
        };
        match (uv, normal) {
            (None, None) => format!("{p}"),
            (Some(t), None) => format!("{p}/{t}"),
            (None, Some(n)) => format!("{p}//{n}"),
            (Some(t), Some(n)) => format!("{p}/{t}/{n}"),
        }
    };
    let face = |points: &[u32], dice: &mut Dice| {
        let corners: Vec<String> = points.iter().map(|&p| corner(p, dice)).collect();
        format!("f {}\n", corners.join(" "))
    };
    let special = (n / 2) * n + n / 2;
    for j in 0..n {
        if shape.object_rows > 0 && j % shape.object_rows == 0 {
            text += &format!("o part{}\n", j / shape.object_rows);
        }
        for i in 0..n {
            if shape.materials && dice.roll(50) == 0 {
                text += &format!("usemtl m{}\n", dice.roll(4));
                text += if dice.roll(2) == 0 {
                    "s off\n"
                } else {
                    "s 1\n"
                };
            }
            let a = j * (n + 1) + i + 6;
            let (b, c, d) = (a + 1, a + n + 2, a + n + 1);
            let cell = j * n + i;
            let some_quad = shape.quad_cells > 0 && dice.roll(shape.quad_cells) == 0;
            if shape.bowtie && cell == special + 3 {
                text += &face(&[a, c, b, d], dice);
                continue;
            }
            if shape.ngon && i + 1 < n && cell == special + 5 {
                // This cell and the next as a triangle and a pentagon.
                text += &face(&[a, b, d], dice);
                text += &face(&[b, b + 1, c + 1, c, d], dice);
                continue;
            }
            if shape.ngon && i > 0 && cell == special + 6 {
                continue;
            }
            if (shape.quad && cell == special) || (some_quad && cell != special + 1) {
                text += &face(&[a, b, c, d], dice);
                continue;
            }
            text += &face(&[a, b, c], dice);
            if shape.flip && cell == special + 1 {
                text += &face(&[a, d, c], dice);
            } else {
                text += &face(&[a, c, d], dice);
            }
            if shape.repeats && cell % 97 == 5 {
                text += &face(&[a, a, b], dice);
            }
            if shape.fan && cell == special + 2 {
                text += &face(&[a, b, 1], dice);
            }
        }
    }
    if shape.repeats {
        text += "f 1 1 6\n";
    }
    if shape.ngon {
        text += "f 2 3 4 5\n";
    }
    if shape.flat {
        text += "f 2 3 4\n";
    }
    text
}

fn options(unit: FileUnit, up_axis: u8) -> IoOptions {
    IoOptions {
        obj_static_mesh: true,
        obj_import_units: unit,
        up_axis,
        ..IoOptions::default()
    }
}

/// E1a (mesh storage): plain files of triangles are built directly, every
/// item of them, and give the scene the old route gives.
#[test]
fn static_obj_built_directly_is_the_scene_built_before() {
    let dressed = Shape {
        side: 40,
        uv: 1,
        normals: 1,
        object_rows: 20,
        materials: true,
        ..Shape::default()
    };
    let cases = [
        (
            "bare",
            Shape {
                side: 40,
                ..Shape::default()
            },
        ),
        ("dressed", dressed),
        (
            "gaps",
            Shape {
                uv: 2,
                normals: 2,
                ..dressed
            },
        ),
        (
            "skipped",
            Shape {
                repeats: true,
                ..dressed
            },
        ),
        (
            "no area",
            Shape {
                flat: true,
                repeats: true,
                uv: 2,
                ..dressed
            },
        ),
        (
            "quads",
            Shape {
                quad_cells: 1,
                ..dressed
            },
        ),
        (
            "mixed",
            Shape {
                quad_cells: 3,
                quad: true,
                repeats: true,
                uv: 2,
                normals: 2,
                ..dressed
            },
        ),
        (
            "n-gons",
            Shape {
                ngon: true,
                quad_cells: 5,
                ..dressed
            },
        ),
        // An object over 10,025 triangles, then small ones that share an item.
        (
            "items",
            Shape {
                side: 100,
                object_rows: 60,
                ..dressed
            },
        ),
    ];
    for (what, shape) in cases {
        let text = obj_text(shape, &mut Dice(0x9e37_79b9_7f4a_7c15));
        let (direct, items) = direct_items(&text);
        assert_eq!(direct, items, "{what}: every item goes the direct way");
        assert!(items > 0, "{what}");
        same_as_before(&text, &options(FileUnit::Meters, 1), what);
        same_as_before(&text, &options(FileUnit::Centimeters, 2), what);
        // Import Normals off: no corner keeps its `vn`.
        let plain = IoOptions {
            obj_import_normals: false,
            ..options(FileUnit::Meters, 1)
        };
        same_as_before(&text, &plain, what);
    }
}

/// Items the direct route can't take go the old way and come out the
/// same: an edge three triangles share, a triangle wound the other way, a
/// quad, an item under the packing size; and a file that fails, fails
/// with the same words.
#[test]
fn static_obj_items_that_are_not_plain_come_out_as_before() {
    let dressed = Shape {
        side: 40,
        uv: 2,
        normals: 2,
        object_rows: 20,
        materials: true,
        repeats: true,
        flat: true,
        ..Shape::default()
    };
    let cases = [
        (
            "fan",
            Shape {
                fan: true,
                ..dressed
            },
        ),
        (
            "flip",
            Shape {
                flip: true,
                ..dressed
            },
        ),
        (
            "bow tie",
            Shape {
                bowtie: true,
                quad_cells: 4,
                ..dressed
            },
        ),
        (
            "small",
            Shape {
                side: 12,
                ..dressed
            },
        ),
    ];
    for (what, shape) in cases {
        let text = obj_text(shape, &mut Dice(0x2545_f491_4f6c_dd1d));
        let (direct, items) = direct_items(&text);
        assert!(direct < items, "{what}: an item goes the old way");
        same_as_before(&text, &options(FileUnit::Meters, 1), what);
    }
    // A point too far away to be valid: the same error from both.
    let far = obj_text(
        Shape {
            side: 40,
            ..Shape::default()
        },
        &mut Dice(1),
    )
    .replacen("v 0 0 0.0", "v 1e12 0 0", 1);
    assert!(old_route(&far, &options(FileUnit::Meters, 1), 1 << 20).is_err());
    same_as_before(&far, &options(FileUnit::Meters, 1), "far");
    // Bad lines and empty files.
    for text in [
        "f 1 2 3\n",
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 9\n",
        "",
        "v 0 0 0\n",
    ] {
        same_as_before(text, &options(FileUnit::Meters, 1), "bad file");
    }
}

/// Random mixes of everything above.
#[test]
fn static_obj_random_files_come_out_as_before() {
    let mut dice = Dice(0x1234_5678_9abc_def1);
    for round in 0..40 {
        let shape = Shape {
            side: 24 + dice.roll(30) as u32,
            uv: dice.roll(3) as u8,
            normals: dice.roll(3) as u8,
            object_rows: [0, 7, 30][dice.roll(3) as usize],
            materials: dice.roll(2) == 0,
            repeats: dice.roll(3) == 0,
            flat: dice.roll(3) == 0,
            fan: dice.roll(6) == 0,
            quad: dice.roll(6) == 0,
            quad_cells: [0, 0, 1, 2, 7][dice.roll(5) as usize],
            ngon: dice.roll(3) == 0,
            bowtie: dice.roll(8) == 0,
            flip: dice.roll(6) == 0,
        };
        let text = obj_text(shape, &mut dice);
        let unit = [FileUnit::Meters, FileUnit::Millimeters][dice.roll(2) as usize];
        let up = 1 + dice.roll(2) as u8;
        same_as_before(&text, &options(unit, up), &format!("round {round}"));
    }
}

/// Opt-in: Import as Static Mesh of a grid of triangles with a `vt` and a
/// `vn` per point, by the old route and the new, as one object and as an
/// object every few rows (about 10,000 triangles an item). Time, and the
/// process's peak memory after each (the new route runs first, so its
/// peak is its own).
/// `cargo test --release -p operandi-core --lib static_obj_speed -- --ignored --nocapture`
#[test]
#[ignore = "opt-in speed probe"]
fn static_obj_speed_probe() {
    let side: u32 = std::env::var("OPERANDI_PROBE_SIDE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1400);
    let peak_mb = || {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                let line = s.lines().find(|l| l.starts_with("VmHWM:"))?;
                line.split_whitespace().nth(1)?.parse::<f64>().ok()
            })
            .map_or(0.0, |kb| kb / 1024.0)
    };
    // `OPERANDI_PROBE_QUADS=1`: a quad a cell instead of two triangles.
    let quads = std::env::var_os("OPERANDI_PROBE_QUADS").is_some();
    for object_rows in [0, 4] {
        let mut text = String::new();
        for j in 0..=side {
            for i in 0..=side {
                text += &format!("v {i} {j} 0.{}\n", (i * 7 + j * 3) % 5);
                text += &format!("vt {} {}\n", i as f64 / side as f64, j as f64 / side as f64);
                text += "vn 0 0 1\n";
            }
        }
        for j in 0..side {
            if object_rows > 0 && j % object_rows == 0 {
                text += &format!("o part{j}\n");
            }
            for i in 0..side {
                let a = j * (side + 1) + i + 1;
                let (b, c, d) = (a + 1, a + side + 2, a + side + 1);
                if quads {
                    text += &format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c} {d}/{d}/{d}\n");
                } else {
                    text += &format!("f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n");
                    text += &format!("f {a}/{a}/{a} {c}/{c}/{c} {d}/{d}/{d}\n");
                }
            }
        }
        let options = options(FileUnit::Meters, 1);
        println!(
            "{} triangles, {} MB of text, {}:",
            2 * side * side,
            text.len() >> 20,
            if object_rows == 0 {
                "one object"
            } else {
                "many objects"
            }
        );
        let t = std::time::Instant::now();
        let (new, _) = new_route(&text, &options, 4 << 20).unwrap();
        println!(
            "  new: {:.0} ms, {} items, peak {:.0} MB",
            t.elapsed().as_secs_f64() * 1e3,
            new.items.len(),
            peak_mb()
        );
        let t = std::time::Instant::now();
        let (old, _) = old_route(&text, &options, 4 << 20).unwrap();
        println!(
            "  old: {:.0} ms, {} items, peak {:.0} MB",
            t.elapsed().as_secs_f64() * 1e3,
            old.items.len(),
            peak_mb()
        );
        assert!(new == old);
    }
}

/// Opt-in: Import as Static Mesh of an OBJ file of your own by one route,
/// from the file's bytes to the checked scene. One route a process, so
/// `/usr/bin/time -l` (macOS) or `-v` (Linux) gives that route's peak
/// memory.
/// `OPERANDI_OBJ_PROBE=<file.obj> OPERANDI_PROBE_ROUTE=old|new cargo test
/// --release -p operandi-core --lib static_obj_file_probe -- --ignored --nocapture`
#[test]
#[ignore = "opt-in speed probe (OPERANDI_OBJ_PROBE, OPERANDI_PROBE_ROUTE)"]
fn static_obj_file_probe() {
    let Some(path) = std::env::var_os("OPERANDI_OBJ_PROBE") else {
        println!("OPERANDI_OBJ_PROBE not set");
        return;
    };
    let new = std::env::var("OPERANDI_PROBE_ROUTE").is_ok_and(|route| route == "new");
    let bytes = std::fs::read(&path).expect("reads the file");
    let megabytes = bytes.len() >> 20;
    // One copy of the text in memory, as in the app.
    let text = String::from_utf8(bytes).expect("the file is UTF-8");
    let options = options(FileUnit::Meters, 1);
    let t = std::time::Instant::now();
    let (scene, _) = match new {
        true => new_route(&text, &options, 4 << 20),
        false => old_route(&text, &options, 4 << 20),
    }
    .expect("imports");
    let seconds = t.elapsed().as_secs_f64();
    let packed = scene.items.iter().filter(|i| i.mesh.is_packed()).count();
    let polygons: usize = scene.items.iter().map(|i| i.mesh.polygon_count()).sum();
    println!(
        "STATIC {} route: {seconds:.2} s, {} items ({packed} packed), {polygons} polygons, {} MB of text, {} threads",
        if new { "new" } else { "old" },
        scene.items.len(),
        megabytes,
        rayon::current_num_threads()
    );
}
