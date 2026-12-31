//! The example renderer kit's helper (helper protocol 2,
//! docs/guide/src/kits/renderers.md): reads a render snapshot (ORS,
//! docs/guide/src/kits/ors.md) and writes `combined.exr`, plus `depth.exr`
//! and `normal.exr` when the snapshot asks for them.
//!
//!     snapshot-preview-helper list
//!     snapshot-preview-helper render <snapshot folder> <output folder>
//!
//! `list` says what the renderer is called and which settings it has;
//! Operandi draws them on the Render item. `render` gets the ones the
//! scene changed in the snapshot's `render.renderer_settings`.
//!
//! It is a template, not a renderer: a brute-force ray cast of the
//! triangles through the camera, each surface its flat OpenPBR base
//! colour, lit by the first distant light (or from the camera when there
//! is none), alpha = coverage. It prints `status:` and `progress:` lines,
//! polls `<output>/.cancel` once a row and then writes what it has, and
//! writes its EXRs with a small hand-written writer, so it needs nothing
//! but serde_json to build.
use serde_json::Value;
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 2 && args[1] == "list" {
        println!("{LIST}");
        return;
    }
    if args.len() != 4 || args[1] != "render" {
        eprintln!("usage: snapshot-preview-helper list | render <snapshot folder> <output folder>");
        std::process::exit(2);
    }
    if let Err(e) = render(Path::new(&args[2]), Path::new(&args[3])) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// The renderer and its settings, as Operandi reads them: a drop-down, a
/// percentage that greys out unless the drop-down says Lit, and a whole
/// number with a range in a tab of its own.
const LIST: &str = r#"{"protocol": 2, "renderers": [
 {"name": "preview", "label": "Snapshot Preview", "supported": true,
  "outputs": ["combined", "depth", "normal"],
  "settings": [
   {"key": "mode", "label": "Shading Mode", "type": "string", "default": "lit",
    "section": "Shading", "hint": "What the picture shows",
    "choices": [{"value": "lit", "label": "Lit"},
                {"value": "flat", "label": "Flat Colour"},
                {"value": "normals", "label": "Normals"}]},
   {"key": "ambient", "label": "Ambient Light", "type": "float", "default": 0.15,
    "min": 0, "max": 1, "unit": "percent", "section": "Shading",
    "hint": "How bright surfaces facing away from the light are",
    "enabled_by": {"key": "mode", "is": ["lit"]}},
   {"key": "block", "label": "Block Size", "type": "int", "default": 1,
    "min": 1, "max": 64, "unit": "px", "tab": "Quality", "section": "Speed",
    "hint": "Trace one ray per block of pixels. Higher is faster and coarser"}]}]}"#;

/// The settings of [`LIST`]; what the scene didn't change is the default.
struct Options {
    mode: String,
    ambient: f64,
    block: usize,
}

impl Options {
    fn read(settings: &Value) -> Self {
        Self {
            mode: settings["mode"].as_str().unwrap_or("lit").to_owned(),
            ambient: settings["ambient"].as_f64().unwrap_or(0.15).clamp(0.0, 1.0),
            block: settings["block"].as_u64().unwrap_or(1).clamp(1, 64) as usize,
        }
    }

    /// The colour of a surface with `colour` and unit normal `n`.
    fn shade(&self, colour: V3, n: V3, to_light: V3) -> V3 {
        match self.mode.as_str() {
            "flat" => colour,
            "normals" => std::array::from_fn(|k| n[k] * 0.5 + 0.5),
            _ => scale(
                colour,
                self.ambient + (1.0 - self.ambient) * dot(n, to_light).max(0.0),
            ),
        }
    }
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn normalize(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 0.0 { scale(a, 1.0 / l) } else { a }
}

/// A row-major 3×4 transform (`f32x12` in the snapshot).
#[derive(Clone, Copy)]
struct Xform([f64; 12]);
impl Xform {
    fn point(&self, p: V3) -> V3 {
        let m = &self.0;
        std::array::from_fn(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3])
    }
    /// Column `c` (0 right, 1 up, 2 back, 3 position).
    fn column(&self, c: usize) -> V3 {
        [self.0[c], self.0[4 + c], self.0[8 + c]]
    }
}

/// The snapshot's binary arrays.
struct Bin(Vec<u8>);
impl Bin {
    /// The floats (or u32s, as f64) of the array `r` points at.
    fn array(&self, r: &Value) -> Result<Vec<f64>, String> {
        let offset = r["offset"].as_u64().ok_or("array without offset")? as usize;
        let count = r["count"].as_u64().ok_or("array without count")? as usize;
        let kind = r["type"].as_str().ok_or("array without type")?;
        let width = match kind {
            "f32" | "u32" => 1,
            "f32x2" => 2,
            "f32x3" | "u32x3" => 3,
            "f32x4" => 4,
            "f32x12" => 12,
            other => return Err(format!("unknown array type {other}")),
        };
        let bytes = self
            .0
            .get(offset..offset + count * width * 4)
            .ok_or("array past the end of scene.bin")?;
        Ok(bytes
            .chunks_exact(4)
            .map(|b| {
                let b = [b[0], b[1], b[2], b[3]];
                if kind.starts_with('u') {
                    f64::from(u32::from_le_bytes(b))
                } else {
                    f64::from(f32::from_le_bytes(b))
                }
            })
            .collect())
    }
}

struct Triangle {
    a: V3,
    e1: V3,
    e2: V3,
    normal: V3,
    colour: V3,
}

fn colour_of(material: &Value) -> V3 {
    let rgb = |v: &Value| -> Option<V3> {
        let a = v.as_array()?;
        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
    };
    let base = &material["openpbr"]["base_color"];
    // A colour, or an image read: this template doesn't load images, so it
    // uses the colour under the image, else mid grey.
    rgb(base)
        .or_else(|| rgb(&base["under"]))
        .unwrap_or([0.5; 3])
}

fn xform(v: &[f64]) -> Xform {
    let mut m = [0.0; 12];
    m.copy_from_slice(&v[..12]);
    Xform(m)
}

/// Every triangle in world space, instances included.
fn triangles(scene: &Value, bin: &Bin) -> Result<Vec<Triangle>, String> {
    let materials = scene["materials"].as_array().cloned().unwrap_or_default();
    let meshes = scene["meshes"].as_array().cloned().unwrap_or_default();
    let mut placements: Vec<(usize, Xform)> = Vec::new();
    for (k, m) in meshes.iter().enumerate() {
        let t: Vec<f64> = m["transform"]
            .as_array()
            .ok_or("mesh without transform")?
            .iter()
            .filter_map(Value::as_f64)
            .collect();
        placements.push((k, xform(&t)));
    }
    for inst in scene["instances"].as_array().cloned().unwrap_or_default() {
        let proto = inst["prototype"].as_u64().ok_or("instance without prototype")? as usize;
        for t in bin.array(&inst["transforms"])?.chunks_exact(12) {
            placements.push((proto, xform(t)));
        }
    }
    let mut out = Vec::new();
    for (k, place) in placements {
        let m = &meshes[k];
        let colour = materials
            .get(m["material"].as_u64().unwrap_or(0) as usize)
            .map_or([0.5; 3], colour_of);
        let p = bin.array(&m["positions"])?;
        let tris = bin.array(&m["triangles"])?;
        let point = |i: f64| {
            let i = i as usize * 3;
            place.point([p[i], p[i + 1], p[i + 2]])
        };
        for t in tris.chunks_exact(3) {
            let (a, b, c) = (point(t[0]), point(t[1]), point(t[2]));
            let (e1, e2) = (sub(b, a), sub(c, a));
            out.push(Triangle {
                a,
                e1,
                e2,
                normal: normalize(cross(e1, e2)),
                colour,
            });
        }
    }
    Ok(out)
}

/// Möller–Trumbore: the distance along `dir` to the triangle, if hit.
fn hit(t: &Triangle, origin: V3, dir: V3) -> Option<f64> {
    let p = cross(dir, t.e2);
    let det = dot(t.e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(origin, t.a);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, t.e1);
    let v = dot(dir, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let d = dot(t.e2, q) * inv;
    (d > 1e-6).then_some(d)
}

fn render(snapshot: &Path, output: &Path) -> Result<(), String> {
    println!("status: Reading the scene");
    let json = std::fs::read(snapshot.join("scene.json")).map_err(|e| format!("scene.json: {e}"))?;
    let scene: Value = serde_json::from_slice(&json).map_err(|e| format!("scene.json: {e}"))?;
    if scene["format"] != "operandi-render-snapshot" || scene["version"] != 1 {
        return Err("not an ORS version 1 snapshot".into());
    }
    let bin = Bin(std::fs::read(snapshot.join("scene.bin")).map_err(|e| format!("scene.bin: {e}"))?);
    let r = &scene["render"];
    let (w, h) = (
        r["width"].as_u64().ok_or("render.width")? as usize,
        r["height"].as_u64().ok_or("render.height")? as usize,
    );
    let wanted: Vec<&str> = r["outputs"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let cam = &scene["camera"];
    let ct: Vec<f64> = cam["transform"]
        .as_array()
        .ok_or("camera.transform")?
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    let cam_x = xform(&ct);
    let (right, up, back, eye) = (
        cam_x.column(0),
        cam_x.column(1),
        cam_x.column(2),
        cam_x.column(3),
    );
    let forward = scale(back, -1.0);
    let ortho = cam["ortho_height"].as_f64();
    let tan_half = (cam["fov_degrees"].as_f64().unwrap_or(50.0).to_radians() / 2.0).tan();
    let aspect = w as f64 / h as f64;
    // The light: the first distant light's travel direction, else the view's.
    let to_light = scene["lights"]
        .as_array()
        .and_then(|ls| ls.iter().find(|l| l["kind"] == "distant"))
        .and_then(|l| {
            let t: Vec<f64> = l["transform"].as_array()?.iter().filter_map(Value::as_f64).collect();
            // A light shines down its own −Z; toward it is its +Z (back).
            Some(normalize(xform(&t).column(2)))
        })
        .unwrap_or(back);
    let options = Options::read(&r["renderer_settings"]);
    println!("status: Gathering triangles");
    let tris = triangles(&scene, &bin)?;
    println!("note: {} triangles, ray cast without a BVH", tris.len());
    let mut combined = vec![0f32; w * h * 4];
    let mut depth = vec![0f32; w * h];
    let mut normal = vec![0f32; w * h * 4];
    let cancel = output.join(".cancel");
    println!("status: Tracing");
    for y in 0..h {
        if cancel.exists() {
            println!("note: Stopped at row {y} of {h}");
            break;
        }
        for x in 0..w {
            let i = y * w + x;
            // A block is its first pixel's ray, copied.
            let first = (y - y % options.block) * w + x - x % options.block;
            if first != i {
                combined.copy_within(first * 4..first * 4 + 4, i * 4);
                normal.copy_within(first * 4..first * 4 + 4, i * 4);
                depth[i] = depth[first];
                continue;
            }
            // Pixel centre in -1..1, +y up.
            let sx = ((x as f64 + 0.5) / w as f64 * 2.0 - 1.0) * aspect;
            let sy = 1.0 - (y as f64 + 0.5) / h as f64 * 2.0;
            let (origin, dir) = match ortho {
                Some(height) => (
                    add(eye, add(scale(right, sx * height / 2.0), scale(up, sy * height / 2.0))),
                    forward,
                ),
                None => (
                    eye,
                    normalize(add(
                        forward,
                        add(scale(right, sx * tan_half), scale(up, sy * tan_half)),
                    )),
                ),
            };
            let nearest = tris
                .iter()
                .filter_map(|t| hit(t, origin, dir).map(|d| (d, t)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((d, t)) = nearest {
                let n = if dot(t.normal, dir) > 0.0 {
                    scale(t.normal, -1.0)
                } else {
                    t.normal
                };
                let shaded = options.shade(t.colour, n, to_light);
                for k in 0..3 {
                    combined[i * 4 + k] = shaded[k] as f32;
                    normal[i * 4 + k] = n[k] as f32;
                }
                combined[i * 4 + 3] = 1.0;
                normal[i * 4 + 3] = 1.0;
                // Depth along the view axis, as Cycles' Z.
                depth[i] = (d * dot(dir, forward)) as f32;
            }
        }
        if y % 8 == 7 || y + 1 == h {
            println!("progress: {:.3}", (y + 1) as f64 / h as f64);
        }
    }
    println!("status: Writing pictures");
    write_exr(&output.join("combined.exr"), w, h, &["A", "B", "G", "R"], |c, i| {
        combined[i * 4 + [3, 2, 1, 0][c]]
    })?;
    println!("picture: combined");
    if wanted.contains(&"depth") {
        write_exr(&output.join("depth.exr"), w, h, &["Y"], |_, i| depth[i])?;
        println!("picture: depth");
    }
    if wanted.contains(&"normal") {
        write_exr(&output.join("normal.exr"), w, h, &["B", "G", "R"], |c, i| {
            normal[i * 4 + [2, 1, 0][c]]
        })?;
        println!("picture: normal");
    }
    Ok(())
}

/// An uncompressed scanline OpenEXR file of float channels. `channels`
/// must be in alphabetical order (the file format's rule); `value(c, i)`
/// is channel `c` of pixel `i` (top row first).
fn write_exr(
    path: &Path,
    w: usize,
    h: usize,
    channels: &[&str],
    value: impl Fn(usize, usize) -> f32,
) -> Result<(), String> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&20000630u32.to_le_bytes()); // magic
    out.extend_from_slice(&2u32.to_le_bytes()); // version 2, scanline
    let attr = |out: &mut Vec<u8>, name: &str, kind: &str, data: &[u8]| {
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.extend_from_slice(kind.as_bytes());
        out.push(0);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    };
    let mut chlist = Vec::new();
    for c in channels {
        chlist.extend_from_slice(c.as_bytes());
        chlist.push(0);
        chlist.extend_from_slice(&2i32.to_le_bytes()); // FLOAT
        chlist.extend_from_slice(&[0, 0, 0, 0]); // pLinear, reserved
        chlist.extend_from_slice(&1i32.to_le_bytes()); // xSampling
        chlist.extend_from_slice(&1i32.to_le_bytes()); // ySampling
    }
    chlist.push(0);
    attr(&mut out, "channels", "chlist", &chlist);
    attr(&mut out, "compression", "compression", &[0]);
    let mut window = Vec::new();
    for v in [0i32, 0, w as i32 - 1, h as i32 - 1] {
        window.extend_from_slice(&v.to_le_bytes());
    }
    attr(&mut out, "dataWindow", "box2i", &window);
    attr(&mut out, "displayWindow", "box2i", &window);
    attr(&mut out, "lineOrder", "lineOrder", &[0]);
    attr(&mut out, "pixelAspectRatio", "float", &1f32.to_le_bytes());
    attr(&mut out, "screenWindowCenter", "v2f", &[0; 8]);
    attr(&mut out, "screenWindowWidth", "float", &1f32.to_le_bytes());
    out.push(0); // end of header
    let line_bytes = channels.len() * w * 4;
    let table_at = out.len();
    let first = (table_at + h * 8) as u64;
    for y in 0..h {
        out.extend_from_slice(&(first + (y * (8 + line_bytes)) as u64).to_le_bytes());
    }
    for y in 0..h {
        out.extend_from_slice(&(y as i32).to_le_bytes());
        out.extend_from_slice(&(line_bytes as i32).to_le_bytes());
        for c in 0..channels.len() {
            for x in 0..w {
                out.extend_from_slice(&value(c, y * w + x).to_le_bytes());
            }
        }
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}
