//! LightWave scene (.lws) export and import.
//!
//! Written from the public LightWave scene file format document (plain
//! text, `LWSC` version 3). A general interchange format, not Modo
//! behavior; nothing here claims Modo parity.
//!
//! Export writes the scene file and, beside it, one LightWave object
//! (`<name>.lwo`) holding every mesh item as a layer in the item's own
//! space ([`lwo_write::Places::Local`]); the scene loads each layer as an
//! object. Group Locators become null objects, cameras and lights their
//! LightWave kinds. Every item keeps its name, its parent (the nearest
//! written item above it) and its local position, rotation and scale.
//! When the scene is animated, each moving item gets a key on every frame
//! of the scene range (linear spans), sampled from what the scene shows.
//!
//! Import reads the objects the scene loads (each `LoadObjectLayer` or
//! `LoadObject` through the LWO reader), null objects, lights and cameras,
//! with their names, parents, pivots and the first key of every motion
//! channel, and the scene's frame rate and range.
//!
//! LightWave is left-handed with Y up and turns items heading (Y), then
//! pitch (X), then bank (Z) in its parent's space: a rotation `Ry(h)
//! Rx(p) Rz(b)`. Mirrored into Operandi's space that is `Ry(-h) Rx(-p)
//! Rz(b)`, which is the ZXY rotation order, so items come in with ZXY.
//!
//! Provisional (docs/SPECIFICATION_QUESTIONS.md, LWS-Q01..Q06): the
//! object path is written absolute; Zoom Factor is read as 1 / tan(half
//! the horizontal field of view); light intensity 100 % is a new light's
//! default; light colours are sRGB; the spotlight cone is a half angle;
//! animation import keeps only the first key.
use super::lwo_write::{self, Places};
use super::{ExportReport, io_options, lwo, write_atomic};
use crate::camera_light::{FilmFit, LightFalloff, LightKind, LightSettings};
use crate::{Result, RotationOrder, Scene, Transform};
use glam::{DMat3, DMat4, DQuat, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Item id prefixes (the top hex digit).
const OBJECT: u32 = 1;
const LIGHT: u32 = 2;
const CAMERA: u32 = 3;

fn item_id(kind: u32, index: usize) -> u32 {
    (kind << 28) | (index as u32 & 0x0FFF_FFFF)
}

/// Operandi's space to LightWave's: turned to Y up, then Z negated.
fn to_lw(turn_to_file: DMat3) -> DMat4 {
    DMat4::from_mat3(DMat3::from_diagonal(DVec3::new(1., 1., -1.)) * turn_to_file)
}

/// Heading, pitch and bank of a LightWave rotation `Ry(h) Rx(p) Rz(b)`.
fn hpb(m: DMat3) -> DVec3 {
    let p = (-m.col(2).y).clamp(-1., 1.).asin();
    let h = m.col(2).x.atan2(m.col(2).z);
    let b = m.col(0).y.atan2(m.col(1).y);
    DVec3::new(h, p, b)
}

fn from_hpb(a: DVec3) -> DMat3 {
    DMat3::from_rotation_y(a.x) * DMat3::from_rotation_x(a.y) * DMat3::from_rotation_z(a.z)
}

/// A number as LightWave writes it.
fn n(v: f64) -> String {
    let v = if v.abs() < 1e-12 { 0. } else { v };
    format!("{v}")
}

fn srgb(c: f64) -> f64 {
    crate::colour_math::linear_to_srgb(c.clamp(0., 1.))
}

// ---------------------------------------------------------------- export

/// One written item.
struct Out {
    id: u64,
    lw: u32,
    parent: Option<u64>,
}

/// Whether a LightWave scene has a kind for this item.
fn is_written(i: &crate::Item) -> bool {
    i.is_mesh() || i.is_transform_locator() || i.camera.is_some() || i.light.is_some()
}

/// The written items as LightWave objects, lights and cameras, each with
/// its nearest written parent.
fn sort_items(scene: &Scene) -> (Vec<Out>, Vec<Out>, Vec<Out>) {
    let written = is_written;
    let mut objects: Vec<Out> = Vec::new();
    let mut lights: Vec<Out> = Vec::new();
    let mut cameras: Vec<Out> = Vec::new();
    for item in scene.items.iter().filter(|i| written(i)) {
        let mut parent = item.parent;
        while let Some(p) = parent.filter(|p| scene.item(*p).is_none_or(|i| !written(i))) {
            parent = scene.item(p).and_then(|i| i.parent);
        }
        let (list, kind) = if item.light.is_some() {
            (&mut lights, LIGHT)
        } else if item.camera.is_some() {
            (&mut cameras, CAMERA)
        } else {
            (&mut objects, OBJECT)
        };
        list.push(Out {
            id: item.id,
            lw: item_id(kind, list.len()),
            parent,
        });
    }
    (objects, lights, cameras)
}

/// Writes the object file beside `path` when the scene has polygons, and
/// returns the name scene lines load it by.
fn write_object_file(path: &Path, scene: &Scene, report: &mut ExportReport) -> Result<String> {
    let object_path = path.with_extension("lwo");
    let has_polygons = scene
        .items
        .iter()
        .any(|i| i.is_mesh() && !i.mesh.faces.is_empty());
    if has_polygons {
        let mut object_report = ExportReport::default();
        let data = lwo_write::write(scene, &mut object_report, Places::Local, false)?;
        write_atomic(&object_path, &data)?;
        report.polygons = object_report.polygons;
        report.notes.extend(object_report.notes);
        report
            .notes
            .push(format!("Objects written to {}", object_path.display()));
    }
    Ok(std::path::absolute(&object_path)
        .unwrap_or(object_path.clone())
        .to_string_lossy()
        .replace('\\', "/"))
}

/// Sampling: each frame of the range when the scene moves.
fn sample_frames(
    scene: &Scene,
    first: i64,
    last: i64,
    report: &mut ExportReport,
) -> (Vec<i64>, Vec<Scene>) {
    let rate = scene.time.rate;
    let animated = !scene.animation.channels.is_empty();
    let mut frames: Vec<i64> = Vec::new();
    let mut posed: Vec<Scene> = Vec::new();
    if animated {
        let count = (last - first + 1).clamp(1, 10_000);
        if last - first + 1 > count {
            report
                .notes
                .push("Animation sampled for the first 10,000 frames only".into());
        }
        for f in first..first + count {
            frames.push(f);
            posed.push(crate::animation::evaluate_at(scene, rate.tick_of(f)).into_owned());
        }
    }
    (frames, posed)
}

/// What writing each item's block needs.
struct Writer<'a> {
    scene: &'a Scene,
    /// Operandi space to LightWave space, and back.
    f: DMat4,
    f_inv: DMat4,
    fps: f64,
    first: i64,
    animated: bool,
    frames: Vec<i64>,
    posed: Vec<Scene>,
    lw_of: &'a BTreeMap<u64, u32>,
}

impl Writer<'_> {
    /// An item's LightWave position, angles and scale in `s`.
    fn local(&self, s: &Scene, o: &Out) -> Result<(DVec3, DVec3, DVec3)> {
        let (f, f_inv) = (self.f, self.f_inv);
        let world = s.world_matrix(o.id)?;
        let parent = match o.parent {
            Some(p) => s.world_matrix(p)?,
            None => DMat4::IDENTITY,
        };
        let m = f * parent.inverse() * world * f_inv;
        let (scale, rotation, translation) = m.to_scale_rotation_translation();
        Ok((translation, hpb(DMat3::from_quat(rotation)), scale))
    }

    fn motion(&self, s: &mut String, o: &Out, channels: usize) -> Result<()> {
        let (scene, animated, fps, first) = (self.scene, self.animated, self.fps, self.first);
        let (frames, posed) = (&self.frames, &self.posed);
        let local = |s: &Scene, o: &Out| self.local(s, o);
        let moves = animated && scene.animation.item_is_animated(o.id);
        let mut keys: Vec<(f64, [f64; 9])> = Vec::new();
        if moves {
            let mut last_angles: Option<DVec3> = None;
            for (i, f) in frames.iter().enumerate() {
                let (t, mut a, sc) = local(&posed[i], o)?;
                // Keep angles continuous from frame to frame.
                if let Some(prev) = last_angles {
                    for k in 0..3 {
                        let tau = std::f64::consts::TAU;
                        a[k] += ((prev[k] - a[k]) / tau).round() * tau;
                    }
                }
                last_angles = Some(a);
                keys.push((
                    (*f as f64) / fps,
                    [t.x, t.y, t.z, a.x, a.y, a.z, sc.x, sc.y, sc.z],
                ));
            }
        } else {
            let (t, a, sc) = local(scene, o)?;
            keys.push((
                (first as f64) / fps,
                [t.x, t.y, t.z, a.x, a.y, a.z, sc.x, sc.y, sc.z],
            ));
        }
        let _ = writeln!(s, "NumChannels {channels}");
        for c in 0..channels {
            let _ = writeln!(s, "Channel {c}");
            let _ = writeln!(s, "{{ Envelope");
            let _ = writeln!(s, "  {}", keys.len());
            let span = if keys.len() > 1 { 3 } else { 0 };
            for (time, values) in &keys {
                let _ = writeln!(s, "  Key {} {} {span} 0 0 0 0 0 0", n(values[c]), n(*time));
            }
            let _ = writeln!(s, "  Behaviors 1 1");
            let _ = writeln!(s, "}}");
        }
        Ok(())
    }

    fn parent_line(&self, s: &mut String, o: &Out) {
        let lw_of = self.lw_of;
        if let Some(p) = o.parent.and_then(|p| lw_of.get(&p)) {
            let _ = writeln!(s, "ParentItem {p:08X}");
        }
    }

    fn object(&self, s: &mut String, o: &Out, meshes: &[u64], object_name: &str) -> Result<()> {
        let scene = self.scene;
        let motion = |s: &mut String, o: &Out, channels: usize| self.motion(s, o, channels);
        let parent_line = |s: &mut String, o: &Out| self.parent_line(s, o);
        let item = scene.item(o.id).ok_or("A written item went missing")?;
        if item.is_mesh() {
            let layer = meshes.iter().position(|m| *m == o.id).unwrap_or(0) + 1;
            let _ = writeln!(s, "LoadObjectLayer {layer} {object_name}");
        } else {
            let _ = writeln!(s, "AddNullObject {}", item.name);
        }
        let _ = writeln!(s, "ShowObject {} 7", if item.visible { 6 } else { 0 });
        let _ = writeln!(s, "ObjectMotion");
        motion(s, o, 9)?;
        parent_line(s, o);
        let _ = writeln!(s, "PivotPosition 0 0 0");
        let _ = writeln!(s);
        Ok(())
    }

    fn light(&self, s: &mut String, o: &Out, notes: &mut BTreeSet<String>) -> Result<()> {
        let scene = self.scene;
        let motion = |s: &mut String, o: &Out, channels: usize| self.motion(s, o, channels);
        let parent_line = |s: &mut String, o: &Out| self.parent_line(s, o);
        let item = scene.item(o.id).ok_or("A written item went missing")?;
        let l = item.light.as_ref().expect("a light");
        let (kind, lw_type) = match l.kind {
            LightKind::Directional => (LightKind::Directional, 0),
            LightKind::Point => (LightKind::Point, 1),
            LightKind::Spot => (LightKind::Spot, 2),
            LightKind::Cylinder => (LightKind::Cylinder, 3),
            LightKind::Area => (LightKind::Area, 4),
            other => {
                notes.insert(format!(
                    "{}: {other:?} lights have no LightWave kind; written as a point light",
                    item.name
                ));
                (LightKind::Point, 1)
            }
        };
        let reference = LightSettings::new(kind).intensity;
        let _ = writeln!(s, "AddLight");
        let _ = writeln!(s, "LightName {}", item.name);
        let _ = writeln!(s, "ShowLight {} 7", u8::from(item.visible));
        let _ = writeln!(s, "LightMotion");
        motion(s, o, 9)?;
        parent_line(s, o);
        let c = l.color.map(srgb);
        let _ = writeln!(s, "LightColor {} {} {}", n(c[0]), n(c[1]), n(c[2]));
        let intensity = if reference > 0. {
            l.intensity / reference
        } else {
            l.intensity
        };
        let _ = writeln!(s, "LightIntensity {}", n(intensity));
        let _ = writeln!(s, "LightType {lw_type}");
        let falloff = match l.falloff {
            LightFalloff::None => 0,
            LightFalloff::InverseDistance => 2,
            LightFalloff::InverseDistanceSquared => 3,
        };
        if lw_type != 0 {
            let _ = writeln!(s, "LightFalloffType {falloff}");
        }
        if lw_type == 2 {
            let _ = writeln!(s, "ConeAngle {}", n((l.cone_angle / 2.).to_degrees()));
            let _ = writeln!(s, "EdgeAngle {}", n(l.soft_edge.to_degrees()));
        }
        let _ = writeln!(s, "ShadowType 1");
        let _ = writeln!(s);
        Ok(())
    }

    fn camera(&self, s: &mut String, o: &Out) -> Result<()> {
        let scene = self.scene;
        let motion = |s: &mut String, o: &Out, channels: usize| self.motion(s, o, channels);
        let parent_line = |s: &mut String, o: &Out| self.parent_line(s, o);
        let item = scene.item(o.id).ok_or("A written item went missing")?;
        let c = item.camera.as_ref().expect("a camera");
        let _ = writeln!(s, "AddCamera");
        let _ = writeln!(s, "CameraName {}", item.name);
        let _ = writeln!(s, "ShowCamera 1 2");
        let _ = writeln!(s, "CameraMotion");
        motion(s, o, 6)?;
        parent_line(s, o);
        let zoom = if c.film_width > 0. {
            2. * c.focal_length / c.film_width
        } else {
            3.2
        };
        let _ = writeln!(s, "ZoomFactor {}", n(zoom));
        let _ = writeln!(s);
        Ok(())
    }
}

/// Write `path` (.lws) and its object file beside it.
pub(super) fn export(path: &Path, scene: &Scene) -> Result<ExportReport> {
    let mut report = ExportReport::default();
    let turn = io_options().file_to_scene().transpose();
    let f = to_lw(turn);
    let f_inv = f.inverse();
    // Which items are written, and as what.
    let meshes: Vec<u64> = scene
        .items
        .iter()
        .filter(|i| i.is_mesh())
        .map(|i| i.id)
        .collect();
    let skipped = scene.items.iter().filter(|i| !is_written(i)).count();
    let (objects, lights, cameras) = sort_items(scene);
    let lw_of: BTreeMap<u64, u32> = objects
        .iter()
        .chain(&lights)
        .chain(&cameras)
        .map(|o| (o.id, o.lw))
        .collect();
    if lw_of.is_empty() {
        return Err(
            "Nothing to export: the scene has no meshes, locators, cameras or lights".into(),
        );
    }

    let object_name = write_object_file(path, scene, &mut report)?;

    // Sampling: each frame of the range when the scene moves.
    let rate = scene.time.rate;
    let fps = rate.as_f64();
    let (first, last) = (
        rate.frame_at(scene.time.start),
        rate.frame_at(scene.time.end),
    );
    let animated = !scene.animation.channels.is_empty();
    let (frames, posed) = sample_frames(scene, first, last, &mut report);
    let mut notes = BTreeSet::new();
    let writer = Writer {
        scene,
        f,
        f_inv,
        fps,
        first,
        animated,
        frames,
        posed,
        lw_of: &lw_of,
    };

    let mut s = String::new();
    let _ = writeln!(s, "LWSC\n3\n");
    let _ = writeln!(s, "FirstFrame {first}");
    let _ = writeln!(s, "LastFrame {last}");
    let _ = writeln!(s, "FrameStep 1");
    let _ = writeln!(s, "PreviewFirstFrame {first}");
    let _ = writeln!(s, "PreviewLastFrame {last}");
    let _ = writeln!(s, "PreviewFrameStep 1");
    let _ = writeln!(s, "CurrentFrame {}", scene.time.current_frame());
    let _ = writeln!(s, "FramesPerSecond {}", n(fps));
    let _ = writeln!(s);
    for o in &objects {
        writer.object(&mut s, o, &meshes, &object_name)?;
    }
    let _ = writeln!(s, "AmbientColor 1 1 1");
    let _ = writeln!(s, "AmbientIntensity 0.05");
    let _ = writeln!(s);
    for o in &lights {
        writer.light(&mut s, o, &mut notes)?;
    }
    for o in &cameras {
        writer.camera(&mut s, o)?;
    }
    write_atomic(path, s.as_bytes())?;
    if skipped > 0 {
        notes.insert(format!(
            "{skipped} item(s) LightWave scenes have no kind for (backdrops, textures and the like) not written; items under them keep their places"
        ));
    }
    if animated {
        notes.insert(format!(
            "Animation written as a key on every frame from {first} to {last}"
        ));
    }
    report.items = lw_of.len();
    report.notes.extend(notes);
    Ok(report)
}

// ---------------------------------------------------------------- import

/// An item as the scene file describes it.
#[derive(Debug, Default)]
struct Entry {
    kind: u32,
    lw: u32,
    name: String,
    /// The object file and layer (1 based) for a loaded object.
    object: Option<(String, Option<u32>)>,
    channels: [Option<f64>; 9],
    parent: Option<u32>,
    pivot: Option<DVec3>,
    hidden: bool,
    light_colour: Option<[f64; 3]>,
    light_intensity: Option<f64>,
    light_type: Option<u32>,
    falloff: Option<u32>,
    cone: Option<f64>,
    edge: Option<f64>,
    zoom: Option<f64>,
}

/// Lines of the file with a cursor.
struct Lines<'a> {
    lines: Vec<&'a str>,
    at: usize,
}
impl<'a> Lines<'a> {
    fn next(&mut self) -> Option<&'a str> {
        let l = self.lines.get(self.at).map(|l| l.trim());
        self.at += 1;
        l
    }
    fn peek(&self) -> Option<&'a str> {
        self.lines.get(self.at).map(|l| l.trim())
    }
}

/// An `{ Envelope ... }` block: the first key's value and whether there
/// were more keys.
fn envelope(l: &mut Lines<'_>) -> (Option<f64>, bool) {
    // Up to the opening line.
    while let Some(line) = l.peek() {
        if line.starts_with('{') {
            break;
        }
        if line.is_empty() {
            l.next();
            continue;
        }
        return (None, false);
    }
    let mut first = None;
    let mut keys = 0usize;
    let mut depth = 0i32;
    while let Some(line) = l.next() {
        depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
        let mut w = line.split_whitespace();
        if w.next() == Some("Key") {
            keys += 1;
            if first.is_none() {
                first = w.next().and_then(|v| v.parse::<f64>().ok());
            }
        }
        if depth <= 0 {
            break;
        }
    }
    (first, keys > 1)
}

/// A value line that may say `(envelope)` and be followed by one.
fn value_or_envelope(rest: &str, l: &mut Lines<'_>, animated: &mut bool) -> Option<f64> {
    if rest.trim_start().starts_with("(envelope)") {
        let (v, more) = envelope(l);
        *animated |= more;
        v
    } else {
        rest.split_whitespace().next().and_then(|v| v.parse().ok())
    }
}

/// Where an object the scene names is: as written, beside the scene, in
/// the content folder above it, or in an Objects folder.
fn object_file(name: &str, folder: &Path) -> Option<PathBuf> {
    let clean = name.trim().trim_matches('"').replace('\\', "/");
    let clean = match clean.split_once(':') {
        Some((volume, rest)) if volume.len() > 1 && !rest.starts_with('/') => rest.to_owned(),
        _ => clean,
    };
    let given = PathBuf::from(&clean);
    let base = given.file_name().map(PathBuf::from)?;
    let up = folder.parent().map(Path::to_path_buf);
    let mut tries = vec![given.clone()];
    if given.is_relative() {
        tries.push(folder.join(&given));
        if let Some(up) = &up {
            tries.push(up.join(&given));
        }
    }
    tries.push(folder.join(&base));
    tries.push(folder.join("Objects").join(&base));
    if let Some(up) = &up {
        tries.push(up.join("Objects").join(&base));
    }
    tries.into_iter().find(|t| t.is_file())
}

/// What the scene file's lines say, before anything is built.
#[derive(Default)]
struct Parsed {
    entries: Vec<Entry>,
    /// How many objects, lights, cameras (and bones) have started so far.
    counts: [usize; 4],
    fps: Option<f64>,
    range: (Option<i64>, Option<i64>),
    animated: bool,
    more: BTreeSet<String>,
}

fn hex(w: &str) -> Option<u32> {
    u32::from_str_radix(w, 16).ok()
}

/// Starts a new item of `kind`, with the file's own id when it gives one.
fn start(counts: &mut [usize; 4], entries: &mut Vec<Entry>, kind: u32, explicit: Option<u32>) {
    let index = counts[kind as usize];
    counts[kind as usize] += 1;
    entries.push(Entry {
        kind,
        lw: explicit.unwrap_or_else(|| item_id(kind, index)),
        channels: [
            None,
            None,
            None,
            None,
            None,
            None,
            Some(1.),
            Some(1.),
            Some(1.),
        ],
        ..Default::default()
    });
}

/// One line of the file: timing, a new item, or a setting of the last
/// item. Light and camera settings are in `light_line`.
fn item_line(s: &mut Parsed, l: &mut Lines<'_>, version: u32, word: &str, rest: &str) {
    let Parsed {
        entries,
        counts,
        fps,
        range,
        animated,
        ..
    } = s;
    match word {
        "FramesPerSecond" => *fps = rest.parse::<f64>().ok(),
        "FirstFrame" => range.0 = rest.parse::<i64>().ok(),
        "LastFrame" => range.1 = rest.parse::<i64>().ok(),
        "LoadObjectLayer" => {
            let (layer, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let layer = layer.parse::<u32>().ok();
            let after = after.trim_start();
            // Later versions put the item's id before the file name.
            let (id, file) = match after.split_once(char::is_whitespace) {
                Some((first, f)) if first.len() == 8 && hex(first).is_some() => (hex(first), f),
                _ => (None, after),
            };
            start(counts, entries, OBJECT, id);
            let e = entries.last_mut().expect("just added");
            e.object = Some((file.trim().to_owned(), layer));
        }
        "LoadObject" => {
            start(counts, entries, OBJECT, None);
            let e = entries.last_mut().expect("just added");
            e.object = Some((rest.to_owned(), None));
        }
        "AddNullObject" => {
            let mut w = rest.splitn(2, char::is_whitespace);
            let first = w.next().unwrap_or("");
            let (id, name) = match w.next() {
                Some(name) if first.len() == 8 && hex(first).is_some() => (hex(first), name),
                _ => (None, rest),
            };
            start(counts, entries, OBJECT, id);
            entries.last_mut().expect("just added").name = name.trim().to_owned();
        }
        "AddLight" => start(
            counts,
            entries,
            LIGHT,
            rest.split_whitespace().next().and_then(hex),
        ),
        "AddCamera" => start(
            counts,
            entries,
            CAMERA,
            rest.split_whitespace().next().and_then(hex),
        ),
        "LightName" | "CameraName" => {
            if let Some(e) = entries.last_mut() {
                e.name = rest.to_owned();
            }
        }
        "ObjectMotion" | "LightMotion" | "CameraMotion" => motion(entries, l, animated),
        "ParentItem" | "ParentObject" => {
            if let Some(e) = entries.last_mut() {
                e.parent = if word == "ParentItem" {
                    hex(rest)
                } else {
                    // Older files name an object by its place, from 1.
                    rest.parse::<usize>()
                        .ok()
                        .and_then(|i| i.checked_sub(1))
                        .map(|i| item_id(OBJECT, i))
                };
            }
        }
        "PivotPosition" | "PivotPoint" => {
            let v: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            if let (Some(e), [x, y, z, ..]) = (entries.last_mut(), v.as_slice()) {
                e.pivot = Some(DVec3::new(*x, *y, *z));
            }
        }
        "ShowObject" | "ShowLight" => {
            if let Some(e) = entries.last_mut() {
                e.hidden = rest.split_whitespace().next() == Some("0");
            }
        }
        _ => light_line(s, l, version, word, rest),
    }
}

/// An item's motion block: its nine channels at their first key.
fn motion(entries: &mut [Entry], l: &mut Lines<'_>, animated: &mut bool) {
    let Some(e) = entries.last_mut() else {
        return;
    };
    if l.peek().is_some_and(|p| p.starts_with("NumChannels")) {
        let count: usize = l
            .next()
            .and_then(|p| p.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        for _ in 0..count.min(9) {
            // Peek first: a short block mustn't eat the next line.
            let Some(c) = l
                .peek()
                .and_then(|p| p.strip_prefix("Channel"))
                .and_then(|v| v.trim().parse::<usize>().ok())
            else {
                break;
            };
            l.next();
            let (v, more_keys) = envelope(l);
            *animated |= more_keys;
            if c < 9
                && let Some(v) = v
            {
                e.channels[c] = Some(v);
            }
        }
    } else {
        // Before version 3: a channel count, a key count, then
        // per key a line of values and a line of spline data.
        // Angles are degrees there.
        let numbers = |line: Option<&str>| -> Vec<f64> {
            line.unwrap_or("")
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect()
        };
        let _ = l.next();
        let keys = numbers(l.next()).first().copied().unwrap_or(0.) as usize;
        *animated |= keys > 1;
        if keys > 0 {
            let v = numbers(l.next());
            for (c, value) in v.iter().take(9).enumerate() {
                e.channels[c] = Some(if (3..6).contains(&c) {
                    value.to_radians()
                } else {
                    *value
                });
            }
            let _ = l.next();
            for _ in 1..keys {
                let _ = l.next();
                let _ = l.next();
            }
        }
    }
}

/// A light or camera setting of the last item.
fn light_line(s: &mut Parsed, l: &mut Lines<'_>, version: u32, word: &str, rest: &str) {
    let Parsed {
        entries,
        animated,
        more,
        ..
    } = s;
    match word {
        "LightColor" => {
            let v: Vec<f64> = rest
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            if let (Some(e), [r, g, b, ..]) = (entries.last_mut(), v.as_slice()) {
                let c = [*r, *g, *b];
                // Older files count 0 to 255.
                let c = if c.iter().any(|v| *v > 1.) || version < 3 {
                    c.map(|v| v / 255.)
                } else {
                    c
                };
                e.light_colour = Some(c);
            }
        }
        "LightIntensity" | "LgtIntensity" => {
            let v = value_or_envelope(rest, l, animated);
            if let Some(e) = entries.last_mut() {
                e.light_intensity = v;
            }
        }
        "LightType" => {
            if let Some(e) = entries.last_mut() {
                e.light_type = rest.parse().ok();
            }
        }
        "LightFalloffType" => {
            if let Some(e) = entries.last_mut() {
                e.falloff = rest.parse().ok();
            }
        }
        "ConeAngle" => {
            let v = value_or_envelope(rest, l, animated);
            if let Some(e) = entries.last_mut() {
                e.cone = v;
            }
        }
        "EdgeAngle" => {
            let v = value_or_envelope(rest, l, animated);
            if let Some(e) = entries.last_mut() {
                e.edge = v;
            }
        }
        "ZoomFactor" => {
            let v = value_or_envelope(rest, l, animated);
            if let Some(e) = entries.last_mut() {
                e.zoom = v;
            }
        }
        "AddBone" | "BoneName" => {
            more.insert("Bones left out".into());
        }
        _ => {}
    }
}

/// The items the entries made, by the file's ids and in the file's order.
struct Made {
    made: BTreeMap<u32, u64>,
    /// (item, entry) with the item's layer pivot.
    placed_entries: Vec<(u64, usize, DVec3)>,
    /// Every layer read from the object files, and the ones the scene uses.
    loaded: BTreeSet<u64>,
    claimed: BTreeSet<u64>,
}

/// Makes an item for every entry; each object file is read once.
fn make_items(
    entries: &[Entry],
    path: &Path,
    turn: DMat3,
    scene: &mut Scene,
    more: &mut BTreeSet<String>,
) -> Result<Made> {
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut files: BTreeMap<String, Option<Vec<lwo::Placed>>> = BTreeMap::new();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    let mut made: BTreeMap<u32, u64> = BTreeMap::new();
    // (item, entry) with the item's layer pivot.
    let mut placed_entries: Vec<(u64, usize, DVec3)> = Vec::new();
    let mut loaded: BTreeSet<u64> = BTreeSet::new();
    for (k, e) in entries.iter().enumerate() {
        let (item, pivot) = if let Some((name, layer)) = &e.object {
            if !files.contains_key(name) {
                let read = match object_file(name, &folder) {
                    Some(p) => operandi_files::read_whole(&p, crate::MAX_IMPORT_BYTES)
                        .and_then(|bytes| lwo::add_object(scene, &bytes, &p, turn, more)),
                    None => Err("not found beside the scene".to_owned()),
                };
                match read {
                    Ok(placed) => {
                        loaded.extend(placed.iter().map(|p| p.item));
                        files.insert(name.clone(), Some(placed));
                    }
                    Err(err) => {
                        more.insert(format!("Object '{name}' left out: {err}"));
                        files.insert(name.clone(), None);
                    }
                }
            }
            let Some(Some(placed)) = files.get(name) else {
                continue;
            };
            let found = match layer {
                Some(l) => placed
                    .iter()
                    .find(|p| u32::from(p.number) + 1 == *l)
                    .or_else(|| placed.iter().find(|p| p.order + 1 == *l as usize)),
                None => placed.first(),
            };
            let Some(found) = found.copied() else {
                more.insert(format!(
                    "Object '{name}': its layer {} has no polygons; left out",
                    layer.unwrap_or(1)
                ));
                continue;
            };
            if claimed.insert(found.item) {
                (found.item, found.pivot)
            } else {
                // The same layer loaded again: a copy sharing its mesh.
                let source = scene
                    .item(found.item)
                    .ok_or("A loaded object went missing")?;
                let (mesh, name) = (source.mesh.clone(), source.name.clone());
                scene.new_mesh_named(Some(name))?;
                let copy = scene.items.last_mut().expect("just added");
                copy.mesh = mesh;
                (copy.id, found.pivot)
            }
        } else {
            add_plain_item(scene, e)?
        };
        made.entry(e.lw).or_insert(item);
        placed_entries.push((item, k, pivot));
    }
    Ok(Made {
        made,
        placed_entries,
        loaded,
        claimed,
    })
}

/// A null, light or camera: the item and its (zero) layer pivot.
fn add_plain_item(scene: &mut Scene, e: &Entry) -> Result<(u64, DVec3)> {
    Ok(match e.kind {
        OBJECT => {
            let name = (!e.name.is_empty()).then(|| e.name.clone());
            (scene.add_group_locator_named(name)?, DVec3::ZERO)
        }
        LIGHT => {
            let kind = match e.light_type.unwrap_or(0) {
                1 => LightKind::Point,
                2 => LightKind::Spot,
                3 => LightKind::Cylinder,
                4 => LightKind::Area,
                _ => LightKind::Directional,
            };
            let mut settings = LightSettings::new(kind);
            if let Some(c) = e.light_colour {
                settings.color = c.map(|v| crate::colour_math::srgb_to_linear(v.clamp(0., 1.)));
            }
            if let Some(i) = e.light_intensity {
                settings.intensity *= i.max(0.);
            }
            if kind != LightKind::Directional {
                settings.falloff = match e.falloff {
                    Some(0) => LightFalloff::None,
                    Some(1 | 2) => LightFalloff::InverseDistance,
                    Some(3) => LightFalloff::InverseDistanceSquared,
                    _ => settings.falloff,
                };
            }
            if kind == LightKind::Spot {
                if let Some(c) = e.cone {
                    settings.cone_angle = (2. * c).clamp(0.1, 179.9).to_radians();
                }
                if let Some(edge) = e.edge {
                    settings.soft_edge = edge.max(0.).to_radians();
                }
            }
            let id = scene.add_light(settings, Transform::default())?;
            if let Some(item) = scene.items.iter_mut().find(|i| i.id == id)
                && !e.name.is_empty()
            {
                item.name = e.name.clone();
            }
            (id, DVec3::ZERO)
        }
        _ => {
            let mut settings = crate::camera_light::new_scene_camera_settings();
            if let Some(z) = e.zoom.filter(|z| z.is_finite() && *z > 0.) {
                settings.film_fit = FilmFit::Horizontal;
                settings.focal_length = z * settings.film_width / 2.;
            }
            let id = scene.add_camera(settings, Transform::default())?;
            if let Some(item) = scene.items.iter_mut().find(|i| i.id == id)
                && !e.name.is_empty()
            {
                item.name = e.name.clone();
            }
            scene.render_camera.get_or_insert(id);
            (id, DVec3::ZERO)
        }
    })
}

/// Gives every item its transform, visibility, pivot shift and parent.
fn place_items(
    scene: &mut Scene,
    entries: &[Entry],
    placed_entries: &[(u64, usize, DVec3)],
    made: &BTreeMap<u32, u64>,
    turn: DMat3,
) {
    let f = to_lw(turn.transpose());
    let f_inv = f.inverse();
    for (item, k, layer_pivot) in placed_entries {
        let e = &entries[*k];
        let c = |i: usize, d: f64| e.channels[i].filter(|v| v.is_finite()).unwrap_or(d);
        let t = DVec3::new(c(0, 0.), c(1, 0.), c(2, 0.));
        let a = DVec3::new(c(3, 0.), c(4, 0.), c(5, 0.));
        let sc = DVec3::new(c(6, 1.), c(7, 1.), c(8, 1.));
        let m_lw =
            DMat4::from_translation(t) * DMat4::from_mat3(from_hpb(a)) * DMat4::from_scale(sc);
        let m = f_inv * m_lw * f;
        let (scale, rotation, translation) = m.to_scale_rotation_translation();
        let mut transform = Transform::default();
        let order = RotationOrder::Zxy;
        transform.set_rotation_order(order);
        transform.translation = translation;
        transform.rotation = order.angles(normalized(rotation));
        transform.scale = scale;
        // The layer's points sit around its own pivot; a scene pivot
        // elsewhere moves them by the difference.
        let shift = match e.pivot {
            Some(p) if e.object.is_some() => {
                *layer_pivot - (f_inv.transform_point3(p) - f_inv.transform_point3(DVec3::ZERO))
            }
            _ => DVec3::ZERO,
        };
        let parent = e
            .parent
            .and_then(|p| made.get(&p))
            .copied()
            .filter(|p| p != item);
        let Some(it) = scene.items.iter_mut().find(|i| i.id == *item) else {
            continue;
        };
        it.transform = transform;
        if e.hidden {
            it.visible = false;
        }
        if shift != DVec3::ZERO && it.is_mesh() {
            let mut mesh: crate::Mesh = (*it.mesh).clone();
            for v in &mut mesh.vertices {
                *v += shift;
            }
            it.mesh = mesh.into();
        }
        it.parent = parent;
    }
}

/// No loops: a parent that leads back to the item is dropped.
fn drop_parent_loops(scene: &mut Scene) {
    let ids: Vec<u64> = scene.items.iter().map(|i| i.id).collect();
    for id in ids {
        let mut seen = BTreeSet::from([id]);
        let mut p = scene.item(id).and_then(|i| i.parent);
        while let Some(at) = p {
            if !seen.insert(at) {
                if let Some(it) = scene.items.iter_mut().find(|i| i.id == id) {
                    it.parent = None;
                }
                break;
            }
            p = scene.item(at).and_then(|i| i.parent);
        }
    }
}

/// The scene's frame rate and frame range.
fn set_time(scene: &mut Scene, fps: Option<f64>, range: (Option<i64>, Option<i64>)) {
    if let Some(rate) = fps.filter(|f| f.is_finite() && *f > 0.) {
        let rate = crate::time_tick::FrameRate::from_f64(rate);
        scene.time.rate = rate;
        if let (Some(a), Some(b)) = range
            && b >= a
        {
            scene.time.start = rate.tick_of(a);
            scene.time.end = rate.tick_of(b);
            scene.time.current = scene.time.start;
        }
    }
}

/// Read a LightWave scene and the objects it loads into a new scene.
pub(super) fn import(
    bytes: &[u8],
    path: &Path,
    turn: DMat3,
    notes: &mut Vec<String>,
) -> Result<Scene> {
    let text = String::from_utf8_lossy(bytes);
    let mut l = Lines {
        lines: text.lines().collect(),
        at: 0,
    };
    if l.next() != Some("LWSC") {
        return Err("This isn't a LightWave scene (no LWSC header)".into());
    }
    let version: u32 = l.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut s = Parsed::default();
    while let Some(line) = l.next() {
        let (word, rest) = line
            .split_once(char::is_whitespace)
            .map(|(a, b)| (a, b.trim()))
            .unwrap_or((line, ""));
        item_line(&mut s, &mut l, version, word, rest);
    }
    let Parsed {
        entries,
        fps,
        range,
        animated,
        mut more,
        ..
    } = s;
    let mut scene = Scene::default();
    let Made {
        made,
        placed_entries,
        loaded,
        claimed,
    } = make_items(&entries, path, turn, &mut scene, &mut more)?;
    // Layers the scene doesn't load go; the scene holds the hierarchy.
    let unused: BTreeSet<u64> = loaded
        .iter()
        .filter(|id| !claimed.contains(id))
        .copied()
        .collect();
    scene.items.retain(|i| !unused.contains(&i.id));
    for item in &mut scene.items {
        item.parent = None;
    }
    place_items(&mut scene, &entries, &placed_entries, &made, turn);
    drop_parent_loops(&mut scene);
    set_time(&mut scene, fps, range);
    if animated {
        more.insert("Animation left out: items come in at their first key".into());
    }
    if scene.items.is_empty() {
        return Err(
            "The scene loads nothing Operandi can import; current document preserved".into(),
        );
    }
    let first = scene
        .items
        .iter()
        .find(|i| i.is_mesh() && !i.mesh.faces.is_empty())
        .or(scene.items.first())
        .map(|i| i.id);
    scene.select_item(first);
    scene.validate()?;
    notes.extend(more);
    Ok(scene)
}

fn normalized(q: DQuat) -> DQuat {
    if q.is_finite() && q.length_squared() > 0. {
        q.normalize()
    } else {
        DQuat::IDENTITY
    }
}
