//! Reading USD files in pure Rust (USD roadmap step 7, #231): a prototype
//! of the bridge's reader (bridge/operandi_usd_read.cpp) on the `openusd`
//! crate, behind the `usd-reader-rs` feature.
//!
//! It walks the stage the same way and describes it as the same JSON and
//! numbered buffers the C++ reader hands over (`stage.rs`), so the import
//! (`import.rs`) is shared and the two readers can be compared file by
//! file (`read_rs_tests.rs`). Each function names the C++ function it
//! follows. Differences from OpenUSD that matter are noted where they are
//! handled; the rest are listed in docs/USD_RUST_READER.md.
use crate::stage::StageData;
use openusd::usd::Object as _;
use openusd::{gf, sdf, usd, vt};
use openusd_schemas::geom::{self, XformCommonAPI};
use serde_json::{Map, Value as J, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

type R<T> = std::result::Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// C++ `UsdTimeCode::EarliestTime()`: the first sample, or the default.
const TIME: usd::TimeCode = usd::TimeCode::EARLIEST;

/// A number JSON can hold (NaN and infinities become 0), like the C++ `num`.
fn num(v: f64) -> J {
    if v.is_finite() { json!(v) } else { json!(0) }
}

/// Reads the USD file at `path` (C++ `ou_read_open`).
pub fn read(path: &Path) -> R<StageData> {
    let (json, buffers) = read_raw(path)?;
    StageData::from_value(json, buffers)
}

/// The description as JSON and its buffers, before parsing (the readers'
/// comparison test reads both this way).
pub fn read_raw(path: &Path) -> R<(J, Vec<Vec<u8>>)> {
    read_raw_with(path, &Compose::default())
}

/// How to compose a stage beyond the file itself (read_rs_variants.rs):
/// a session layer of variant selections, and which payloads stay out.
#[derive(Clone, Copy, Debug, Default)]
pub struct Compose<'a> {
    pub session: Option<&'a Path>,
    /// Payload prims left unloaded.
    pub unload: &'a [String],
    /// Load no payload at all (Import's "Load payloads" off).
    pub load_none: bool,
}

/// Reads `path` composed as `compose` says.
pub fn read_composed(path: &Path, compose: &Compose) -> R<StageData> {
    let (json, buffers) = read_raw_with(path, compose)?;
    StageData::from_value(json, buffers)
}

fn read_raw_with(path: &Path, compose: &Compose) -> R<(J, Vec<Vec<u8>>)> {
    let mut builder = usd::Stage::builder().schema_registry(openusd_schemas::schema_registry());
    if let Some(session) = compose.session {
        builder = builder.session_layer(session.to_string_lossy().into_owned());
    }
    if compose.load_none {
        builder = builder.load(usd::InitialLoadSet::LoadNone);
    }
    let stage = builder
        .open(&path.to_string_lossy())
        .map_err(|e| format!("Couldn't open the USD file: {e}"))?;
    for prim in compose.unload {
        stage
            .unload(prim.as_str())
            .map_err(|e| format!("Can't unload {prim}: {e}"))?;
    }
    // The C++ reader refuses these because OpenUSD crashes on them; the
    // import can't place samples without a positive rate either.
    let tcps = stage.time_codes_per_second();
    if tcps.is_nan() || tcps <= 0.0 || !tcps.is_finite() {
        return Err(format!(
            "The file's timeCodesPerSecond is {tcps:.6}; OpenUSD can't read a stage's animation unless it is positive"
        ));
    }
    LINKS.with(|l| *l.borrow_mut() = links(path));
    let mut walker = Walker::new(stage.clone());
    walker.root_dir = path
        .canonicalize()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let root = stage.prim(sdf::Path::abs_root()).map_err(err)?;
    for child in root.filtered_children(children()).map_err(err)? {
        walker.walk(&child, -1, -1)?;
    }
    let json = walker.json()?;
    Ok((json, walker.buffers))
}

thread_local! {
    /// (real folder, folder as given) for each folder above the opened file
    /// that a symlink moves: the openusd crate reports layers by their real
    /// paths, where the C++ reader keeps the path as opened (the import
    /// compares picture paths against folders the user named).
    static LINKS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The folders above `path` whose real path differs from the path as
/// given, deepest first.
fn links(path: &Path) -> Vec<(String, String)> {
    let Ok(given) = std::path::absolute(path) else {
        return Vec::new();
    };
    // OpenUSD folds `.` and `..` out of the path it was given (but keeps
    // symlinks), so compare real folders against the folded path.
    let given = folded(&given);
    let mut out = Vec::new();
    for dir in given.ancestors().skip(1) {
        if let Ok(real) = dir.canonicalize()
            && real != dir
        {
            out.push((
                real.to_string_lossy().into_owned(),
                dir.to_string_lossy().into_owned(),
            ));
        }
    }
    out
}

/// `path` with `.` and `..` folded away without following symlinks.
fn folded(path: &Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut out = std::path::PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(c);
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `path` with a real folder put back as the path the file was opened
/// through (see `LINKS`).
fn as_opened(path: &str) -> String {
    LINKS.with(|l| {
        for (real, given) in l.borrow().iter() {
            if let Some(rest) = path.strip_prefix(real.as_str())
                && (rest.is_empty() || rest.starts_with('/') || rest.starts_with('['))
            {
                return format!("{given}{rest}");
            }
        }
        path.to_string()
    })
}

/// Writes the asset `resolved` names (a file, or `package.usdz[inner]`) to
/// `destination` (C++ `ou_copy_asset`).
pub fn copy_asset(resolved: &str, destination: &Path) -> R<()> {
    let bytes = match openusd::ar::split_package_relative_path_outer(resolved) {
        Some((package, inner)) => {
            let mut archive = openusd::usdz::Archive::open(&package).map_err(err)?;
            archive.entry(&inner).map_err(err)?.to_vec()
        }
        None => std::fs::read(resolved).map_err(|e| format!("Couldn't open {resolved}: {e}"))?,
    };
    std::fs::write(destination, bytes)
        .map_err(|e| format!("Couldn't write {}: {e}", destination.display()))
}

// ---------------------------------------------------------------------------
// Values (the C++ helpers above `Walker`).

/// A primvar's or attribute's values as flat floats and the components per
/// element (C++ `flat_floats`); `None` for types it doesn't read.
fn flat_floats(v: &vt::Value) -> Option<(Vec<f32>, usize)> {
    use vt::Value as V;
    Some(match v {
        V::Vec2fVec(a) => (a.iter().flat_map(|e| [e.x, e.y]).collect(), 2),
        V::Vec2dVec(a) => (a.iter().flat_map(|e| [e.x as f32, e.y as f32]).collect(), 2),
        V::Vec3fVec(a) => (a.iter().flat_map(|e| [e.x, e.y, e.z]).collect(), 3),
        V::Vec3dVec(a) => (
            a.iter()
                .flat_map(|e| [e.x as f32, e.y as f32, e.z as f32])
                .collect(),
            3,
        ),
        V::Vec4fVec(a) => (a.iter().flat_map(|e| [e.x, e.y, e.z, e.w]).collect(), 4),
        V::FloatVec(a) => (a.clone(), 1),
        V::DoubleVec(a) => (a.iter().map(|&d| d as f32).collect(), 1),
        // Integer primvars come as floats; the type name says they were
        // integers.
        V::IntVec(a) => (a.iter().map(|&i| i as f32).collect(), 1),
        V::Vec2iVec(a) => (a.iter().flat_map(|e| [e.x as f32, e.y as f32]).collect(), 2),
        V::Vec3iVec(a) => (
            a.iter()
                .flat_map(|e| [e.x as f32, e.y as f32, e.z as f32])
                .collect(),
            3,
        ),
        V::Vec4iVec(a) => (
            a.iter()
                .flat_map(|e| [e.x as f32, e.y as f32, e.z as f32, e.w as f32])
                .collect(),
            4,
        ),
        V::Vec4dVec(a) => (
            a.iter()
                .flat_map(|e| [e.x as f32, e.y as f32, e.z as f32, e.w as f32])
                .collect(),
            4,
        ),
        V::HalfVec(a) => (a.iter().map(|h| h.to_f32()).collect(), 1),
        _ => return None,
    })
}

/// A float2 primvar without the texture-coordinate role that is still a UV
/// set by name (C++ `uv_by_name`).
fn uv_by_name(name: &str) -> bool {
    let b = name.as_bytes();
    name == "st"
        || name == "UVMap"
        || name == "map1"
        || name.starts_with("st_")
        || name.starts_with("st:")
        || (b.len() > 2 && name.starts_with("st") && b[2].is_ascii_digit())
        || name.starts_with("uv")
        || name.starts_with("UV")
}

/// A customData value as JSON (C++ `custom_json`).
fn custom_json(v: &vt::Value) -> J {
    use vt::Value as V;
    match v {
        V::String(s) => json!(s),
        V::Token(t) => json!(t.as_str()),
        V::Bool(b) => json!(b),
        V::Int(i) => json!(i),
        V::Int64(i) => json!(i),
        V::Double(d) => num(*d),
        V::Float(f) => num(*f as f64),
        V::IntVec(a) => json!(a),
        V::StringVec(a) => json!(a),
        V::Dictionary(d) => {
            let mut m = Map::new();
            for (k, v) in d.iter() {
                m.insert(k.to_string(), custom_json(v));
            }
            J::Object(m)
        }
        _ => J::Null,
    }
}

/// What Operandi wrote in `object`'s customData (the "operandi" key), as a
/// dictionary (C++ `operandi_custom`).
fn operandi_custom(object: &impl usd::Object) -> Option<J> {
    match object.custom_data_by_key("operandi").ok().flatten() {
        Some(v @ vt::Value::Dictionary(_)) => Some(custom_json(&v)),
        _ => None,
    }
}

fn put_custom(o: &mut Map<String, J>, object: &impl usd::Object) {
    if let Some(c) = operandi_custom(object) {
        o.insert("custom".into(), c);
    }
}

fn matrix_json(m: &gf::Mat4d) -> J {
    J::Array(m.0.iter().map(|&v| num(v)).collect())
}

/// Plain translate / rotate / scale and the rotation order when the ops
/// are that without a pivot (C++ `trs_json`).
fn trs_json(prim: &usd::Prim, time: Option<usd::TimeCode>) -> Option<J> {
    geom::Xformable::from_prim(prim.clone()).ok()??;
    let api = XformCommonAPI::from_prim_unchecked(prim.clone());
    let v = api.xform_vectors_by_accumulation(time).ok()?;
    if v.pivot != gf::vec3f(0.0, 0.0, 0.0) {
        return None;
    }
    let order = format!("{:?}", v.rotation_order);
    let t = v.translation;
    let (r, s) = (v.rotation, v.scale);
    Some(json!({
        "t": [num(t.x), num(t.y), num(t.z)],
        "r": [num(r.x as f64), num(r.y as f64), num(r.z as f64)],
        "s": [num(s.x as f64), num(s.y as f64), num(s.z as f64)],
        "order": order,
    }))
}

/// A number as text for material values (C++ prints `%.17g`; the import
/// only parses the numbers back, so the shortest exact text is the same).
fn fmt_num(v: f64) -> String {
    if v.is_finite() {
        format!("{v}")
    } else {
        "0".into()
    }
}

/// The keys a material input's or interface's value adds (C++
/// `value_json`): "value" (and for assets "resolved" and "anchored"), or
/// "unsupported" with the type, or nothing when it has no value.
fn value_json(attr: &usd::Attribute) -> Option<Map<String, J>> {
    use vt::Value as V;
    let v = attr.get_at::<vt::Value>(None).ok().flatten()?;
    let mut o = Map::new();
    let text = match &v {
        V::AssetPath(a) => {
            let written = a.authored_path.clone();
            o.insert("value".into(), json!(written));
            o.insert(
                "resolved".into(),
                json!(as_opened(a.resolved_path().unwrap_or(""))),
            );
            o.insert(
                "anchored".into(),
                json!(as_opened(&anchored(attr, &written))),
            );
            return Some(o);
        }
        V::Float(f) => fmt_num(*f as f64),
        V::Double(d) => fmt_num(*d),
        V::Int(i) => i.to_string(),
        V::Bool(b) => b.to_string(),
        V::Token(t) => t.as_str().to_string(),
        V::String(s) => s.clone(),
        V::Vec2f(e) => format!("{}, {}", fmt_num(e.x as f64), fmt_num(e.y as f64)),
        V::Vec3f(e) => format!(
            "{}, {}, {}",
            fmt_num(e.x as f64),
            fmt_num(e.y as f64),
            fmt_num(e.z as f64)
        ),
        V::Vec4f(e) => format!(
            "{}, {}, {}, {}",
            fmt_num(e.x as f64),
            fmt_num(e.y as f64),
            fmt_num(e.z as f64),
            fmt_num(e.w as f64)
        ),
        V::Vec3d(e) => format!("{}, {}, {}", fmt_num(e.x), fmt_num(e.y), fmt_num(e.z)),
        other => {
            o.insert("unsupported".into(), json!(type_name_of(other)));
            return Some(o);
        }
    };
    o.insert("value".into(), json!(text));
    Some(o)
}

/// A value's C++ type name, for "unsupported" (only reported, never read).
fn type_name_of(v: &vt::Value) -> String {
    let d = format!("{v:?}");
    d.split(['(', ' ', '{']).next().unwrap_or("").to_string()
}

/// The written asset path made absolute against the layer that wrote it
/// (C++ `SdfComputeAssetPathRelativeToLayer` over the property stack).
fn anchored(attr: &usd::Attribute, written: &str) -> String {
    if written.is_empty() || Path::new(written).is_absolute() {
        return written.to_string();
    }
    let Ok(stack) = attr.property_stack() else {
        return String::new();
    };
    for site in stack {
        let layer = site.layer;
        let Some(real) = layer.resolved_path().map(str::to_string) else {
            continue;
        };
        if let Some((package, inner)) = openusd::ar::split_package_relative_path_outer(&real) {
            let dir = Path::new(&inner)
                .parent()
                .map(|p| p.to_string_lossy().to_string());
            let joined = match dir {
                Some(d) if !d.is_empty() => format!("{d}/{written}"),
                _ => written.trim_start_matches("./").to_string(),
            };
            return openusd::ar::join_package_relative_path(&package, &normalize(&joined));
        }
        let dir = Path::new(&real).parent().unwrap_or(Path::new(""));
        return normalize(&dir.join(written).to_string_lossy());
    }
    String::new()
}

/// Drops "." and folds ".." in a slash-separated path.
fn normalize(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." if out.last().is_some_and(|p| !p.is_empty() && *p != "..") => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out.join("/")
}

/// The prim's ColorSpaceAPI colour space, or its attribute's colorSpace
/// metadata, or "" (C++ `colour_space`).
fn colour_space(prim: &usd::Prim, attr: Option<&usd::Attribute>) -> String {
    if let Some(a) = attr
        && a.has_color_space().unwrap_or(false)
    {
        return a
            .color_space()
            .ok()
            .flatten()
            .map(|t| t.as_str().to_string())
            .unwrap_or_default();
    }
    match prim.attribute("colorSpace:name").get::<vt::Value>() {
        Ok(Some(vt::Value::Token(t))) => t.as_str().to_string(),
        _ => String::new(),
    }
}

const CAMERA_ATTRIBUTES: &[&str] = &[
    "projection",
    "focalLength",
    "horizontalAperture",
    "verticalAperture",
    "horizontalApertureOffset",
    "verticalApertureOffset",
    "clippingRange",
    "fStop",
    "focusDistance",
];
const LIGHT_ATTRIBUTES: &[&str] = &[
    "inputs:intensity",
    "inputs:exposure",
    "inputs:color",
    "inputs:enableColorTemperature",
    "inputs:colorTemperature",
    "inputs:normalize",
    "inputs:diffuse",
    "inputs:specular",
    "inputs:radius",
    "inputs:width",
    "inputs:height",
    "inputs:length",
    "inputs:angle",
    "inputs:shaping:cone:angle",
    "inputs:shaping:cone:softness",
    "inputs:shaping:focus",
    "inputs:texture:format",
    "treatAsPoint",
    "treatAsLine",
];

/// {"name": value} for the attributes in `names` that have a value,
/// authored or the schema's fallback (C++ `attributes_json`).
fn attributes_json(
    prim: &usd::Prim,
    names: &[&str],
    time: Option<usd::TimeCode>,
) -> Map<String, J> {
    use vt::Value as V;
    let mut o = Map::new();
    for name in names {
        let attr = prim.attribute(*name);
        let Ok(Some(v)) = attr.get_at::<vt::Value>(time) else {
            continue;
        };
        let value = match v {
            V::Float(f) => num(f as f64),
            V::Double(d) => num(d),
            V::Bool(b) => json!(b),
            V::Token(t) => json!(t.as_str()),
            V::Vec2f(e) => json!([num(e.x as f64), num(e.y as f64)]),
            V::Vec3f(e) => json!([num(e.x as f64), num(e.y as f64), num(e.z as f64)]),
            _ => continue,
        };
        o.insert((*name).to_string(), value);
    }
    o
}

/// The transform's samples when it has two or more (C++
/// `xform_samples_json`).
fn xform_samples_json(prim: &usd::Prim) -> Option<J> {
    use openusd_schemas::geom::XformableExt as _;
    let xf = geom::Xformable::from_prim(prim.clone()).ok()??;
    if !xf.transform_might_be_time_varying().ok()? {
        return None;
    }
    let times = xf.time_samples().ok()?;
    if times.len() < 2 {
        return None;
    }
    let mut local = Vec::new();
    let mut trs = Vec::new();
    for &t in &times {
        let code = Some(usd::TimeCode::new(t));
        let m = xf.local_transform(code).unwrap_or(gf::Mat4d::IDENTITY);
        local.push(matrix_json(&m));
        trs.push(trs_json(prim, code).unwrap_or(J::Null));
    }
    Some(json!({
        "times": times.iter().map(|&t| num(t)).collect::<Vec<_>>(),
        "local": local,
        "trs": trs,
    }))
}

/// The union of `names`' sample times and their values at each, when
/// there are two or more (C++ `attribute_samples_json`).
fn attribute_samples_json(prim: &usd::Prim, names: &[&str]) -> Option<J> {
    let mut all: Vec<f64> = Vec::new();
    for name in names {
        let attr = prim.attribute(*name);
        if attr.might_be_time_varying().unwrap_or(false)
            && let Ok(times) = attr.time_sample_times()
        {
            all.extend(times);
        }
    }
    all.sort_by(f64::total_cmp);
    all.dedup();
    if all.len() < 2 {
        return None;
    }
    let values: Vec<J> = all
        .iter()
        .map(|&t| J::Object(attributes_json(prim, names, Some(usd::TimeCode::new(t)))))
        .collect();
    Some(json!({"times": all.iter().map(|&t| num(t)).collect::<Vec<_>>(), "values": values}))
}

// ---------------------------------------------------------------------------
// The walk.

struct Walker {
    stage: usd::Stage,
    buffers: Vec<Vec<u8>>,
    prims: Vec<J>,
    meshes: Vec<J>,
    mesh_of: HashMap<sdf::Path, usize>,
    materials: Vec<J>,
    material_of: HashMap<sdf::Path, usize>,
    skipped: Vec<J>,
    skeletons: Vec<J>,
    /// The opened file's folder, for portable asset paths in origins.
    root_dir: std::path::PathBuf,
}

fn is_a(prim: &usd::Prim, schema: &str) -> bool {
    prim.is_a(schema).unwrap_or(false)
}

impl Walker {
    fn new(stage: usd::Stage) -> Self {
        Walker {
            stage,
            buffers: Vec::new(),
            prims: Vec::new(),
            meshes: Vec::new(),
            mesh_of: HashMap::new(),
            materials: Vec::new(),
            material_of: HashMap::new(),
            skipped: Vec::new(),
            skeletons: Vec::new(),
            root_dir: std::path::PathBuf::new(),
        }
    }

    /// Stores bytes as a new buffer; returns its JSON reference (C++
    /// `Out::buffer`).
    fn buffer(&mut self, bytes: Vec<u8>, ty: &str, count: usize) -> J {
        self.buffers.push(bytes);
        json!({"buffer": self.buffers.len() - 1, "type": ty, "count": count})
    }
    fn ints(&mut self, a: &[i32]) -> J {
        self.buffer(
            a.iter().flat_map(|v| v.to_ne_bytes()).collect(),
            "i32",
            a.len(),
        )
    }
    fn floats(&mut self, a: &[f32]) -> J {
        self.buffer(
            a.iter().flat_map(|v| v.to_ne_bytes()).collect(),
            "f32",
            a.len(),
        )
    }
    fn points(&mut self, a: &[gf::Vec3f]) -> J {
        let bytes = a
            .iter()
            .flat_map(|p| [p.x, p.y, p.z])
            .flat_map(|v| v.to_ne_bytes())
            .collect();
        self.buffer(bytes, "f32x3", a.len())
    }
    fn doubles(&mut self, a: &[f64]) -> J {
        self.buffer(
            a.iter().flat_map(|v| v.to_ne_bytes()).collect(),
            "f64",
            a.len(),
        )
    }

    fn prim_at(&self, path: &sdf::Path) -> Option<usd::Prim> {
        let p = self.stage.prim(path.clone()).ok()?;
        p.is_valid().unwrap_or(false).then_some(p)
    }

    /// A Skeleton: joints, bind and rest transforms, world and animation
    /// (C++ `skeleton_json`).
    fn skeleton_json(&mut self, prim: &usd::Prim) -> J {
        let tokens = |attr: usd::Attribute| -> Vec<String> {
            match attr.get_at::<vt::Value>(None) {
                Ok(Some(vt::Value::TokenVec(t))) => {
                    t.iter().map(|t| t.as_str().to_string()).collect()
                }
                _ => Vec::new(),
            }
        };
        let matrices = |attr: usd::Attribute| -> Vec<J> {
            match attr.get_at::<vt::Value>(None) {
                Ok(Some(vt::Value::Matrix4dVec(m))) => m.iter().map(matrix_json).collect(),
                _ => Vec::new(),
            }
        };
        let joints = tokens(prim.attribute("joints"));
        let world = world_transform(prim);
        let mut s = json!({
            "path": prim.path().to_string(),
            "joints": joints,
            "bind": matrices(prim.attribute("bindTransforms")),
            "rest": matrices(prim.attribute("restTransforms")),
            "world": matrix_json(&world),
        });
        let sources = prim
            .relationship("skel:animationSource")
            .forwarded_targets()
            .unwrap_or_default();
        let anim = sources.first().and_then(|p| self.prim_at(p));
        if let Some(anim) = anim.filter(|a| is_a(a, "SkelAnimation")) {
            let order = tokens(anim.attribute("joints"));
            let mut times = anim
                .attribute("rotations")
                .time_sample_times()
                .unwrap_or_default();
            let default_only = times.is_empty();
            if default_only {
                times.push(f64::NAN);
            }
            let (mut t, mut tr, mut ro, mut sc) = (vec![], vec![], vec![], vec![]);
            for &time in &times {
                let code = (!time.is_nan()).then(|| usd::TimeCode::new(time));
                let get = |name: &str| {
                    anim.attribute(name)
                        .get_at::<vt::Value>(code)
                        .ok()
                        .flatten()
                };
                t.push(num(if time.is_nan() { 0.0 } else { time }));
                tr.push(match get("translations") {
                    Some(vt::Value::Vec3fVec(v)) => v
                        .iter()
                        .map(|e| json!([num(e.x as f64), num(e.y as f64), num(e.z as f64)]))
                        .collect(),
                    _ => vec![],
                });
                ro.push(match get("rotations") {
                    Some(vt::Value::QuatfVec(v)) => v
                        .iter()
                        .map(|q| {
                            json!([
                                num(q.w as f64),
                                num(q.x as f64),
                                num(q.y as f64),
                                num(q.z as f64)
                            ])
                        })
                        .collect(),
                    _ => vec![],
                });
                sc.push(match get("scales") {
                    Some(vt::Value::Vec3hVec(v)) => v
                        .iter()
                        .map(|e| json!([num(e.x.to_f64()), num(e.y.to_f64()), num(e.z.to_f64())]))
                        .collect(),
                    _ => vec![],
                });
            }
            s["anim"] = json!({
                "joints": order, "times": t, "translations": tr, "rotations": ro, "scales": sc,
            });
        }
        s
    }

    /// The material's index in `materials`, described once (C++
    /// `material_index`), or -1 for none.
    fn material_index(&mut self, material: Option<usd::Prim>) -> R<i64> {
        let Some(m) = material else {
            return Ok(-1);
        };
        if let Some(&i) = self.material_of.get(m.path()) {
            return Ok(i as i64);
        }
        let mut net = Network::new(&m);
        let surface = net.terminal("outputs:surface");
        let mtlx = net.terminal("outputs:mtlx:surface");
        let nodes = net.json();
        let mut o = Map::new();
        o.insert("path".into(), json!(m.path().to_string()));
        o.insert("name".into(), json!(prim_name(&m)));
        o.insert("surface".into(), json!(surface));
        o.insert("mtlx".into(), json!(mtlx));
        o.insert("nodes".into(), nodes);
        if let Ok(Some(vt::Value::Bool(true))) = m.custom_data_by_key("operandi:materialxGraph") {
            let (graph, terminal) = graph_json(&m);
            o.insert("graph".into(), graph);
            o.insert("graph_terminal".into(), json!(terminal));
        }
        self.materials.push(J::Object(o));
        let index = self.materials.len() - 1;
        self.material_of.insert(m.path().clone(), index);
        Ok(index as i64)
    }

    /// The prim's bound material (C++ `ComputeBoundMaterial()`, all
    /// purposes).
    fn bound_material(&self, prim: &usd::Prim) -> Option<usd::Prim> {
        use openusd_schemas::shade::MaterialBindingAPI;
        let api = MaterialBindingAPI::from_prim_unchecked(prim.clone());
        let m = api.bound_material("", true).ok()??;
        Some(openusd::usd::SchemaBase::prim(&m).clone())
    }

    /// The mesh data of `prim`, shared by every instance of one prototype
    /// (C++ `mesh_index`).
    fn mesh_index(&mut self, prim: &usd::Prim) -> R<usize> {
        let key = prototype_key(prim);
        if let Some(&i) = self.mesh_of.get(&key) {
            return Ok(i);
        }
        let get = |name: &str| {
            prim.attribute(name)
                .get_at::<vt::Value>(TIME)
                .ok()
                .flatten()
        };
        let token = |name: &str| match prim.attribute(name).get::<vt::Value>() {
            Ok(Some(vt::Value::Token(t))) => t.as_str().to_string(),
            _ => String::new(),
        };
        let points = match get("points") {
            Some(vt::Value::Vec3fVec(p)) => p,
            _ => Vec::new(),
        };
        let ints_of = |v: Option<vt::Value>| match v {
            Some(vt::Value::IntVec(a)) => a,
            _ => Vec::new(),
        };
        let counts = ints_of(get("faceVertexCounts"));
        let indices = ints_of(get("faceVertexIndices"));
        let mut o = Map::new();
        o.insert("points".into(), self.points(&points));
        o.insert("counts".into(), self.ints(&counts));
        o.insert("indices".into(), self.ints(&indices));
        o.insert("orientation".into(), json!(token("orientation")));
        o.insert("scheme".into(), json!(token("subdivisionScheme")));
        o.insert("boundary".into(), json!(token("interpolateBoundary")));
        o.insert(
            "fvli".into(),
            json!(token("faceVaryingLinearInterpolation")),
        );
        for (attr, key) in [
            ("creaseIndices", "creaseIndices"),
            ("creaseLengths", "creaseLengths"),
            ("cornerIndices", "cornerIndices"),
            ("holeIndices", "holes"),
        ] {
            let a = ints_of(get(attr));
            if !a.is_empty() {
                let r = self.ints(&a);
                o.insert(key.into(), r);
            }
        }
        for attr in ["creaseSharpnesses", "cornerSharpnesses"] {
            if let Some(vt::Value::FloatVec(f)) = get(attr)
                && !f.is_empty()
            {
                let r = self.floats(&f);
                o.insert(attr.into(), r);
            }
        }

        // Normals: primvars:normals wins over the normals attribute.
        let primvars = geom::PrimvarsAPI::from_prim_unchecked(prim.clone());
        let pn = primvars.primvar("normals").ok();
        let mut normals = None;
        if let Some(pn) = pn
            .as_ref()
            .filter(|p| p.attribute().has_value().unwrap_or(false))
            && let Ok(Some(v)) = pn.get_at::<vt::Value>(TIME)
            && let Some((values, 3)) = flat_floats(&v)
        {
            let mut n = Map::new();
            n.insert(
                "interpolation".into(),
                json!(
                    pn.interpolation_token()
                        .map(|t| t.as_str().to_string())
                        .unwrap_or_default()
                ),
            );
            n.insert("values".into(), self.floats(&values));
            if let Ok(Some(idx)) = pn.indices(TIME)
                && !idx.is_empty()
            {
                n.insert("indices".into(), self.ints(&idx));
            }
            normals = Some(J::Object(n));
        } else if let Some(vt::Value::Vec3fVec(n)) = get("normals")
            && !n.is_empty()
        {
            let values: Vec<f32> = n.iter().flat_map(|e| [e.x, e.y, e.z]).collect();
            let interpolation = match prim
                .attribute("normals")
                .metadata::<vt::Value>("interpolation")
            {
                Ok(Some(vt::Value::Token(t))) => t.as_str().to_string(),
                _ => "vertex".to_string(),
            };
            normals = Some(json!({"interpolation": interpolation, "values": self.floats(&values)}));
        }
        if let Some(n) = normals {
            o.insert("normals".into(), n);
        }

        let mut list = Vec::new();
        for pv in primvars.primvars_with_values().unwrap_or_default() {
            let name = pv.primvar_name().to_string();
            let custom = operandi_custom(pv.attribute());
            let element_size = pv.element_size().unwrap_or(1);
            if name == "normals" || (element_size != 1 && custom.is_none()) {
                continue;
            }
            let Ok(Some(v)) = pv.get_at::<vt::Value>(TIME) else {
                continue;
            };
            let Some((values, mut dims)) = flat_floats(&v) else {
                continue;
            };
            let Ok(Some(ty)) = pv.attribute().type_name() else {
                continue;
            };
            let role = ty.role().map(|r| format!("{r:?}")).unwrap_or_default();
            let kind = if custom.is_some() {
                dims *= element_size.max(1) as usize;
                "operandi"
            } else if role == "TextureCoordinate"
                || (dims == 2 && ty.is_array() && role.is_empty() && uv_by_name(&name))
            {
                "uv"
            } else if role == "Color" && (dims == 3 || dims == 4) {
                "color"
            } else if name == "displayOpacity" && dims == 1 {
                "opacity"
            } else if name.starts_with("skel:") || !ty.is_array() || element_size != 1 {
                continue;
            } else {
                "foreign"
            };
            let scalar = ty
                .scalar_type()
                .map(|s| s.as_str().to_string())
                .unwrap_or_else(|| ty.as_str().to_string());
            let mut e = Map::new();
            e.insert("name".into(), json!(name));
            e.insert("kind".into(), json!(kind));
            e.insert("dims".into(), json!(dims));
            e.insert("type".into(), json!(scalar));
            e.insert("role".into(), json!(role));
            e.insert(
                "interpolation".into(),
                json!(
                    pv.interpolation_token()
                        .map(|t| t.as_str().to_string())
                        .unwrap_or_default()
                ),
            );
            e.insert("values".into(), self.floats(&values));
            if let Ok(Some(idx)) = pv.indices(TIME)
                && !idx.is_empty()
            {
                e.insert("indices".into(), self.ints(&idx));
            }
            if custom.is_some() {
                let u = pv.unauthored_values_index().unwrap_or(-1);
                if u >= 0 {
                    e.insert("unauthored".into(), json!(u));
                }
            }
            if let Some(c) = custom {
                e.insert("custom".into(), c);
            }
            list.push(J::Object(e));
        }
        o.insert("primvars".into(), J::Array(list));

        // Parts and selection sets: every subset but material bindings.
        let mut groups = Vec::new();
        for sub in subsets_of(prim) {
            let family = token_of(&sub, "familyName");
            if family == "materialBind" {
                continue;
            }
            let element = token_of(&sub, "elementType");
            let members = match sub.attribute("indices").get_at::<vt::Value>(TIME) {
                Ok(Some(vt::Value::IntVec(a))) => a,
                _ => Vec::new(),
            };
            let mut g = Map::new();
            g.insert("name".into(), json!(prim_name(&sub)));
            g.insert("family".into(), json!(family));
            g.insert("elementType".into(), json!(element));
            g.insert("indices".into(), self.ints(&members));
            put_custom(&mut g, &sub);
            groups.push(J::Object(g));
        }
        o.insert("groups".into(), J::Array(groups));

        // Blend shapes and skinning (UsdSkelBindingAPI).
        let mut shapes = Vec::new();
        let skel_bound = prim.has_api_schema("SkelBindingAPI").unwrap_or(false);
        if skel_bound {
            let names = match prim.attribute("skel:blendShapes").get::<vt::Value>() {
                Ok(Some(vt::Value::TokenVec(t))) => t,
                _ => Vec::new(),
            };
            let targets = prim
                .relationship("skel:blendShapeTargets")
                .forwarded_targets()
                .unwrap_or_default();
            for (i, target) in targets.iter().enumerate() {
                let Some(shape) = self.prim_at(target).filter(|p| is_a(p, "BlendShape")) else {
                    continue;
                };
                let Ok(Some(vt::Value::Vec3fVec(offsets))) =
                    shape.attribute("offsets").get::<vt::Value>()
                else {
                    continue;
                };
                let point_indices = match shape.attribute("pointIndices").get::<vt::Value>() {
                    Ok(Some(vt::Value::IntVec(a))) => a,
                    _ => Vec::new(),
                };
                let name = names
                    .get(i)
                    .map(|t| t.as_str().to_string())
                    .unwrap_or_else(|| prim_name(&shape));
                let mut b = Map::new();
                b.insert("name".into(), json!(name));
                b.insert("offsets".into(), self.points(&offsets));
                if !point_indices.is_empty() {
                    b.insert("pointIndices".into(), self.ints(&point_indices));
                }
                put_custom(&mut b, &shape);
                shapes.push(J::Object(b));
            }
        }
        o.insert("blendShapes".into(), J::Array(shapes));
        if skel_bound && let Some(skin) = self.skin_json(prim) {
            o.insert("skin".into(), skin);
        }
        put_custom(&mut o, prim);
        self.meshes.push(J::Object(o));
        let index = self.meshes.len() - 1;
        self.mesh_of.insert(key, index);
        Ok(index)
    }

    /// The mesh's skinning (the skin part of C++ `mesh_index`).
    fn skin_json(&mut self, prim: &usd::Prim) -> Option<J> {
        // The skeleton bound here or on the nearest ancestor (C++
        // GetInheritedSkeleton).
        let mut skeleton = None;
        let mut at = Some(prim.clone());
        while let Some(p) = at {
            if let Ok(t) = p.relationship("skel:skeleton").forwarded_targets()
                && let Some(t) = t.first()
            {
                skeleton = self.prim_at(t).filter(|s| is_a(s, "Skeleton"));
                break;
            }
            at = p.parent();
        }
        let skeleton = skeleton?;
        let primvars = geom::PrimvarsAPI::from_prim_unchecked(prim.clone());
        let ip = primvars.primvar("skel:jointIndices").ok()?;
        let wp = primvars.primvar("skel:jointWeights").ok()?;
        let Ok(Some(vt::Value::IntVec(indices))) = ip.get_at::<vt::Value>(TIME) else {
            return None;
        };
        let Ok(Some(vt::Value::FloatVec(weights))) = wp.get_at::<vt::Value>(TIME) else {
            return None;
        };
        let geom_bind = match prim
            .attribute("primvars:skel:geomBindTransform")
            .get::<vt::Value>()
        {
            Ok(Some(vt::Value::Matrix4d(m))) => m,
            _ => gf::Mat4d::IDENTITY,
        };
        let method = match prim
            .attribute("primvars:skel:skinningMethod")
            .get::<vt::Value>()
        {
            Ok(Some(vt::Value::Token(t))) if !t.as_str().is_empty() => t.as_str().to_string(),
            _ => "classicLinear".to_string(),
        };
        let order: Vec<String> = match prim.attribute("skel:joints").get::<vt::Value>() {
            Ok(Some(vt::Value::TokenVec(t))) => t.iter().map(|t| t.as_str().to_string()).collect(),
            _ => Vec::new(),
        };
        let element_size = ip.element_size().unwrap_or(1);
        Some(json!({
            "skeleton": skeleton.path().to_string(),
            "elementSize": element_size,
            "indices": self.ints(&indices),
            "weights": self.floats(&weights),
            "geomBind": matrix_json(&geom_bind),
            "method": method,
            "joints": order,
        }))
    }

    /// A BasisCurves or NurbsCurves prim as a "mesh" with no polygons (C++
    /// `curves_index`).
    fn curves_index(&mut self, prim: &usd::Prim) -> R<usize> {
        let key = prototype_key(prim);
        if let Some(&i) = self.mesh_of.get(&key) {
            return Ok(i);
        }
        let get = |name: &str| {
            prim.attribute(name)
                .get_at::<vt::Value>(TIME)
                .ok()
                .flatten()
        };
        let points = match get("points") {
            Some(vt::Value::Vec3fVec(p)) => p,
            _ => Vec::new(),
        };
        let counts = match get("curveVertexCounts") {
            Some(vt::Value::IntVec(a)) => a,
            _ => Vec::new(),
        };
        let mut c = Map::new();
        c.insert("schema".into(), json!(type_name(prim)));
        c.insert("vertexCounts".into(), self.ints(&counts));
        if let Some(vt::Value::FloatVec(w)) = get("widths")
            && !w.is_empty()
        {
            c.insert("widths".into(), self.floats(&w));
            let interp = match prim
                .attribute("widths")
                .metadata::<vt::Value>("interpolation")
            {
                Ok(Some(vt::Value::Token(t))) => t.as_str().to_string(),
                _ => "vertex".to_string(),
            };
            c.insert("widthsInterpolation".into(), json!(interp));
        }
        let token = |name: &str| match prim.attribute(name).get::<vt::Value>() {
            Ok(Some(vt::Value::Token(t))) => t.as_str().to_string(),
            _ => String::new(),
        };
        if is_a(prim, "BasisCurves") {
            c.insert("type".into(), json!(token("type")));
            c.insert("basis".into(), json!(token("basis")));
            c.insert("wrap".into(), json!(token("wrap")));
        } else if is_a(prim, "NurbsCurves") {
            let order = match get("order") {
                Some(vt::Value::IntVec(a)) => a,
                _ => Vec::new(),
            };
            c.insert("order".into(), self.ints(&order));
            let doubles = |v: Option<vt::Value>| match v {
                Some(vt::Value::DoubleVec(a)) => a,
                _ => Vec::new(),
            };
            let knots = doubles(get("knots"));
            let weights = doubles(get("pointWeights"));
            let ranges: Vec<f64> = match get("ranges") {
                Some(vt::Value::Vec2dVec(r)) => r.iter().flat_map(|r| [r.x, r.y]).collect(),
                _ => Vec::new(),
            };
            for (name, a) in [
                ("knots", knots),
                ("pointWeights", weights),
                ("ranges", ranges),
            ] {
                if !a.is_empty() {
                    let r = self.doubles(&a);
                    c.insert(name.into(), r);
                }
            }
        }
        put_custom(&mut c, prim);
        let pts = self.points(&points);
        let none_counts = self.ints(&[]);
        let none_indices = self.ints(&[]);
        let s = json!({
            "points": pts, "counts": none_counts, "indices": none_indices,
            "orientation": "rightHanded", "scheme": "none", "boundary": "", "fvli": "",
            "primvars": [], "groups": [], "blendShapes": [], "curves": J::Object(c),
        });
        self.meshes.push(s);
        let index = self.meshes.len() - 1;
        self.mesh_of.insert(key, index);
        Ok(index)
    }

    /// Adds `prim` and, unless it's skipped, what's below it (C++ `walk`).
    fn walk(&mut self, prim: &usd::Prim, parent: i64, proto_of: i64) -> R<()> {
        if !prim.is_active().unwrap_or(false)
            || prim.is_abstract().unwrap_or(false)
            || !prim.is_defined().unwrap_or(false)
        {
            return Ok(());
        }
        let ty = type_name(prim);
        if is_a(prim, "Material")
            || is_a(prim, "Shader")
            || is_a(prim, "NodeGraph")
            || is_a(prim, "GeomSubset")
            || is_a(prim, "BlendShape")
            || matches!(
                ty.as_str(),
                "RenderSettings" | "RenderProduct" | "RenderVar"
            )
        {
            return Ok(());
        }
        if is_a(prim, "Skeleton") {
            let s = self.skeleton_json(prim);
            self.skeletons.push(s);
            return Ok(());
        }
        let imageable = is_a(prim, "Imageable");
        let mut purpose = "default".to_string();
        let mut visible = true;
        if imageable {
            if let Ok(Some(vt::Value::Token(p))) = prim.attribute("purpose").get::<vt::Value>()
                && !p.as_str().is_empty()
            {
                purpose = p.as_str().to_string();
            }
            if let Ok(Some(vt::Value::Token(v))) =
                prim.attribute("visibility").get_at::<vt::Value>(TIME)
            {
                visible = v.as_str() != "invisible";
            }
        }
        let mut s = Map::new();
        s.insert("path".into(), json!(prim.path().to_string()));
        s.insert("name".into(), json!(prim_name(prim)));
        s.insert("type".into(), json!(ty));
        s.insert("parent".into(), json!(parent));
        s.insert("purpose".into(), json!(purpose));
        s.insert("visible".into(), json!(visible));
        if proto_of >= 0 {
            s.insert("protoOf".into(), json!(proto_of));
        }
        if prim.is_instance().unwrap_or(false) {
            s.insert("instance".into(), json!(true));
        }
        // Variant sets as composed and payloads, for the report.
        let sets = prim.variant_sets();
        if let Ok(names) = sets.names()
            && !names.is_empty()
        {
            let mut v = Map::new();
            for name in names {
                let sel = sets
                    .get(&name)
                    .selection()
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                v.insert(name, json!(sel));
            }
            s.insert("variants".into(), J::Object(v));
        }
        if has_payloads(prim) {
            s.insert("payload".into(), json!(true));
            unloaded_json(prim, &mut s);
        }
        // How composition brought the prim in (the item's USD origin).
        let arcs = crate::read_rs_origin::arcs(&self.stage, prim, &self.root_dir);
        if !arcs.is_empty() {
            s.insert("arcs".into(), J::Array(arcs));
        }
        put_custom(&mut s, prim);
        let xformable = is_a(prim, "Xformable");
        if xformable {
            use openusd_schemas::geom::XformableExt as _;
            if let Ok(Some(xf)) = geom::Xformable::from_prim(prim.clone()) {
                let m = xf.local_transform(TIME).unwrap_or(gf::Mat4d::IDENTITY);
                s.insert("local".into(), matrix_json(&m));
                if xf.resets_xform_stack().unwrap_or(false) {
                    s.insert("resetsXform".into(), json!(true));
                }
            }
            if let Some(trs) = trs_json(prim, Some(TIME)) {
                s.insert("trs".into(), trs);
            }
            if let Some(samples) = xform_samples_json(prim) {
                s.insert("xformSamples".into(), samples);
            }
        }
        if is_a(prim, "Camera") {
            s.insert(
                "camera".into(),
                J::Object(attributes_json(prim, CAMERA_ATTRIBUTES, Some(TIME))),
            );
            if let Some(samples) = attribute_samples_json(prim, CAMERA_ATTRIBUTES) {
                s.insert("attributeSamples".into(), samples);
            }
        }
        if prim.has_api_schema("LightAPI").unwrap_or(false) {
            let mut light = attributes_json(prim, LIGHT_ATTRIBUTES, Some(TIME));
            if let Some(picture) = value_json(&prim.attribute("inputs:texture:file")) {
                light.insert("texture".into(), J::Object(picture));
            }
            if let Some(profile) = value_json(&prim.attribute("inputs:shaping:ies:file")) {
                light.insert("ies".into(), J::Object(profile));
            }
            s.insert("light".into(), J::Object(light));
            if let Some(samples) = attribute_samples_json(prim, LIGHT_ATTRIBUTES) {
                s.insert("attributeSamples".into(), samples);
            }
        }
        if ty == "Mesh" || is_a(prim, "Mesh") {
            let mesh = self.mesh_index(prim)?;
            s.insert("mesh".into(), json!(mesh));
            let bound = self.bound_material(prim);
            let material = self.material_index(bound)?;
            s.insert("material".into(), json!(material));
            let mut subsets = Vec::new();
            for sub in subsets_of(prim) {
                if token_of(&sub, "familyName") != "materialBind" {
                    continue;
                }
                let faces = match sub.attribute("indices").get_at::<vt::Value>(TIME) {
                    Ok(Some(vt::Value::IntVec(a))) => a,
                    _ => Vec::new(),
                };
                let bound = self.bound_material(&sub);
                let m = self.material_index(bound)?;
                let faces = self.ints(&faces);
                subsets.push(json!({"name": prim_name(&sub), "faces": faces, "material": m}));
            }
            s.insert("subsets".into(), J::Array(subsets));
        } else if is_a(prim, "Curves") {
            let mesh = self.curves_index(prim)?;
            s.insert("mesh".into(), json!(mesh));
            let bound = self.bound_material(prim);
            let material = self.material_index(bound)?;
            s.insert("material".into(), json!(material));
            s.insert("subsets".into(), json!([]));
        }
        let index = self.prims.len();
        self.prims.push(J::Null);
        if is_a(prim, "PointInstancer") {
            self.instancer(prim, index, &mut s)?;
            self.prims[index] = J::Object(s);
            return Ok(());
        }
        if !xformable && ty != "Scope" && !ty.is_empty() {
            // Not geometry and not a transform: say what was left out.
            self.skipped
                .push(json!({"path": prim.path().to_string(), "type": ty}));
            self.prims.pop();
            return Ok(());
        }
        self.prims[index] = J::Object(s);
        for child in prim.filtered_children(children()).map_err(err)? {
            self.walk(&child, index as i64, proto_of)?;
        }
        Ok(())
    }

    /// A PointInstancer: its prototypes once each, marked, and per-instance
    /// matrices and masks (the instancer part of C++ `walk`).
    fn instancer(&mut self, prim: &usd::Prim, index: usize, s: &mut Map<String, J>) -> R<()> {
        use openusd_schemas::geom::{MaskApplication, PointInstancer, ProtoXformInclusion};
        let targets = prim
            .relationship("prototypes")
            .forwarded_targets()
            .unwrap_or_default();
        let proto_indices = match prim.attribute("protoIndices").get_at::<vt::Value>(TIME) {
            Ok(Some(vt::Value::IntVec(a))) => a,
            _ => Vec::new(),
        };
        let instancer = PointInstancer::from_prim(prim.clone()).map_err(err)?;
        let xforms = match &instancer {
            Some(pi) => pi
                .instance_transforms_at(
                    TIME,
                    TIME,
                    ProtoXformInclusion::Exclude,
                    MaskApplication::Ignore,
                )
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let flat: Vec<f64> = xforms.iter().flat_map(|m| m.0).collect();
        let mut protos = Vec::new();
        for t in &targets {
            let Some(p) = self.prim_at(t) else {
                continue;
            };
            protos.push(self.prims.len());
            self.walk(&p, -1, index as i64)?;
        }
        let ids: Vec<i64> = match prim.attribute("ids").get_at::<vt::Value>(TIME) {
            Ok(Some(vt::Value::Int64Vec(a))) => a,
            _ => Vec::new(),
        };
        let invisible: HashSet<i64> = match prim.attribute("invisibleIds").get_at::<vt::Value>(TIME)
        {
            Ok(Some(vt::Value::Int64Vec(a))) => a.into_iter().collect(),
            _ => HashSet::new(),
        };
        let mask = match &instancer {
            Some(pi) => pi
                .mask_at(TIME, (!ids.is_empty()).then_some(ids.as_slice()))
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let (mut hidden, mut inactive) = (Vec::new(), Vec::new());
        for i in 0..proto_indices.len() {
            let id = ids.get(i).copied().unwrap_or(i as i64);
            if invisible.contains(&id) {
                hidden.push(i as i32);
            } else if i < mask.len() && !mask[i] {
                inactive.push(i as i32);
            }
        }
        let mut o = Map::new();
        o.insert("prototypes".into(), json!(protos));
        o.insert("protoIndices".into(), self.ints(&proto_indices));
        o.insert("matrices".into(), self.doubles(&flat));
        if !hidden.is_empty() {
            o.insert("hidden".into(), self.ints(&hidden));
        }
        if !inactive.is_empty() {
            o.insert("inactive".into(), self.ints(&inactive));
        }
        s.insert("instancer".into(), J::Object(o));
        Ok(())
    }

    /// The RenderSettings prim the stage renders with (C++
    /// `render_settings_prim`): the one renderSettingsPrimPath names, else
    /// the first one.
    fn render_settings_prim(&self) -> Option<usd::Prim> {
        if let Ok(Some(vt::Value::String(named))) =
            self.stage.stage_metadata("renderSettingsPrimPath")
            && !named.is_empty()
            && let Ok(path) = sdf::Path::new(&named)
            && let Some(p) = self.prim_at(&path)
            && type_name(&p) == "RenderSettings"
        {
            return Some(p);
        }
        self.first_prim(|p| type_name(p) == "RenderSettings")
    }

    fn first_prim(&self, test: impl Fn(&usd::Prim) -> bool) -> Option<usd::Prim> {
        let mut paths = Vec::new();
        self.stage
            .traverse(usd::PrimPredicate::DEFAULT, |p| paths.push(p.clone()))
            .ok()?;
        paths
            .into_iter()
            .filter_map(|p| self.prim_at(&p))
            .find(|p| test(p))
    }

    /// The camera the stage renders through (C++ `render_camera`).
    fn render_camera(&self) -> String {
        let camera_of = |p: &usd::Prim| -> String {
            if type_name(p) != "RenderSettings" {
                return String::new();
            }
            p.relationship("camera")
                .forwarded_targets()
                .ok()
                .and_then(|t| t.first().map(|t| t.to_string()))
                .unwrap_or_default()
        };
        if let Ok(Some(vt::Value::String(named))) =
            self.stage.stage_metadata("renderSettingsPrimPath")
            && !named.is_empty()
            && let Ok(path) = sdf::Path::new(&named)
            && let Some(p) = self.prim_at(&path)
        {
            let c = camera_of(&p);
            if !c.is_empty() {
                return c;
            }
        }
        self.first_prim(|p| !camera_of(p).is_empty())
            .map(|p| camera_of(&p))
            .unwrap_or_default()
    }

    /// The RenderSettings description (C++ `render_settings_json`).
    fn render_settings_json(&self) -> Option<J> {
        let p = self.render_settings_prim()?;
        let settings_of = |prim: &usd::Prim, o: &mut Map<String, J>| {
            if let Ok(Some(vt::Value::Vec2i(r))) = prim.attribute("resolution").get::<vt::Value>() {
                o.insert("resolution".into(), json!([r.x, r.y]));
            }
            if let Ok(Some(vt::Value::Float(a))) =
                prim.attribute("pixelAspectRatio").get::<vt::Value>()
            {
                o.insert("pixelAspect".into(), num(a as f64));
            }
            if let Ok(t) = prim.relationship("camera").forwarded_targets()
                && let Some(t) = t.first()
            {
                o.insert("camera".into(), json!(t.to_string()));
            }
        };
        let mut o = Map::new();
        o.insert("path".into(), json!(p.path().to_string()));
        settings_of(&p, &mut o);
        put_custom(&mut o, &p);
        if let Ok(products) = p.relationship("products").forwarded_targets()
            && let Some(first) = products.first()
            && let Some(product) = self.prim_at(first)
        {
            let mut q = Map::new();
            q.insert("path".into(), json!(product.path().to_string()));
            settings_of(&product, &mut q);
            o.insert("product".into(), J::Object(q));
        }
        Some(J::Object(o))
    }

    /// The whole description (C++ `Walker::json`).
    fn json(&mut self) -> R<J> {
        // The token as authored, like C++ UsdGeomGetStageUpAxis: the typed
        // reading refuses "X", which the C++ reader passes on.
        use openusd_schemas::geom::StageMetadata as _;
        let up = match self.stage.up_axis() {
            Ok(Some(token)) => token.as_str().to_string(),
            _ => geom::stage_up_axis(&self.stage)
                .map(|a| a.as_token().to_string())
                .unwrap_or_else(|_| "Y".into()),
        };
        let mpu = geom::stage_meters_per_unit(&self.stage).unwrap_or(0.01);
        let default_prim = self
            .stage
            .default_prim()
            .and_then(|name| sdf::Path::new(&format!("/{}", name.as_str())).ok())
            .filter(|p| self.prim_at(p).is_some())
            .map(|p| p.to_string())
            .unwrap_or_default();
        let mut o = Map::new();
        o.insert("upAxis".into(), json!(up));
        o.insert("metersPerUnit".into(), num(mpu));
        o.insert("defaultPrim".into(), json!(default_prim));
        o.insert("renderCamera".into(), json!(self.render_camera()));
        if let Some(rs) = self.render_settings_json() {
            o.insert("renderSettings".into(), rs);
        }
        o.insert(
            "time".into(),
            json!({
                "timeCodesPerSecond": num(self.stage.time_codes_per_second()),
                "framesPerSecond": num(self.stage.frames_per_second()),
                "start": num(self.stage.start_time_code()),
                "end": num(self.stage.end_time_code()),
                "range": self.stage.has_authored_time_code_range(),
            }),
        );
        o.insert("prims".into(), J::Array(std::mem::take(&mut self.prims)));
        o.insert("meshes".into(), J::Array(std::mem::take(&mut self.meshes)));
        o.insert(
            "materials".into(),
            J::Array(std::mem::take(&mut self.materials)),
        );
        o.insert(
            "skipped".into(),
            J::Array(std::mem::take(&mut self.skipped)),
        );
        o.insert(
            "skeletons".into(),
            J::Array(std::mem::take(&mut self.skeletons)),
        );
        Ok(J::Object(o))
    }
}

fn type_name(prim: &usd::Prim) -> String {
    prim.type_name()
        .ok()
        .flatten()
        .map(|t| t.as_str().to_string())
        .unwrap_or_default()
}

fn token_of(prim: &usd::Prim, name: &str) -> String {
    match prim.attribute(name).get::<vt::Value>() {
        Ok(Some(vt::Value::Token(t))) => t.as_str().to_string(),
        _ => String::new(),
    }
}

/// The GeomSubset children of `prim` (C++ `GetAllGeomSubsets`).
fn subsets_of(prim: &usd::Prim) -> Vec<usd::Prim> {
    prim.filtered_children(usd::PrimPredicate::DEFAULT_PROXIES)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| is_a(c, "GeomSubset"))
        .collect()
}

/// The prim's path, or its prototype prim's for an instance proxy, so all
/// instances share one mesh description.
fn prototype_key(prim: &usd::Prim) -> sdf::Path {
    if prim.is_instance_proxy().unwrap_or(false)
        && let Ok(Some(p)) = prim.prim_in_prototype()
    {
        return p.path().clone();
    }
    prim.path().clone()
}

fn world_transform(prim: &usd::Prim) -> gf::Mat4d {
    geom::XformCache::new(Some(TIME))
        .local_to_world_transform(prim)
        .unwrap_or(gf::Mat4d::IDENTITY)
}

// ---------------------------------------------------------------------------
// Shading.

/// One material's shading network (C++ `Network`).
struct Network {
    material: usd::Prim,
    names: BTreeMap<sdf::Path, String>,
    order: Vec<usd::Prim>,
}

/// The base name of an `inputs:` / `outputs:` property.
fn base_name(name: &str) -> &str {
    name.strip_prefix("inputs:")
        .or_else(|| name.strip_prefix("outputs:"))
        .unwrap_or(name)
}

fn is_output(name: &str) -> bool {
    name.starts_with("outputs:")
}

/// A shading attribute's type name token ("float", "color3f"...).
fn shading_type(attr: &usd::Attribute) -> String {
    attr.type_name()
        .ok()
        .flatten()
        .map(|t| t.as_token().as_str().to_string())
        .unwrap_or_default()
}

/// The attributes `attr` takes its value from (C++
/// `UsdShadeUtils::GetValueProducingAttributes`).
fn value_producing(attr: &usd::Attribute) -> Vec<usd::Attribute> {
    use openusd_schemas::shade::{Input, Output, ProducerFilter, ShadingAttribute};
    let sa: Option<ShadingAttribute> = if is_output(attr.name()) {
        Output::from_attribute(attr.clone()).map(ShadingAttribute::Output)
    } else {
        Input::from_attribute(attr.clone()).map(ShadingAttribute::Input)
    };
    let Some(sa) = sa else {
        return Vec::new();
    };
    let producing = match sa {
        ShadingAttribute::Input(i) => i.value_producing_attributes(ProducerFilter::Any),
        ShadingAttribute::Output(o) => o.value_producing_attributes(ProducerFilter::Any),
    };
    producing
        .unwrap_or_default()
        .into_iter()
        .map(|a| a.into_attribute())
        .collect()
}

/// `attr`'s direct connection sources: (prim, is an output, base name)
/// (C++ `UsdShadeConnectableAPI::GetConnectedSources`).
fn connected_sources(attr: &usd::Attribute, stage: &usd::Stage) -> Vec<(sdf::Path, bool, String)> {
    let mut out = Vec::new();
    for path in attr.connections().unwrap_or_default() {
        // The property's name: what follows the '.' of a property path
        // (`name()` gives the whole last part, "Shader.outputs:out").
        let Some((_, name)) = path.as_str().rsplit_once('.') else {
            continue;
        };
        let name = name.to_string();
        if !(name.starts_with("inputs:") || name.starts_with("outputs:")) {
            continue;
        }
        let prim_path = path.prim_path();
        if stage
            .prim(prim_path.clone())
            .ok()
            .and_then(|p| p.is_valid().ok())
            != Some(true)
        {
            continue;
        }
        out.push((prim_path, is_output(&name), base_name(&name).to_string()));
    }
    out
}

fn shader_id(prim: &usd::Prim) -> Option<String> {
    match prim.attribute("info:id").get::<vt::Value>() {
        Ok(Some(vt::Value::Token(t))) => Some(t.as_str().to_string()),
        _ => None,
    }
}

fn properties_in(prim: &usd::Prim, prefix: &str) -> Vec<usd::Attribute> {
    prim.attributes_in_namespace(prefix.trim_end_matches(':'))
        .unwrap_or_default()
}

impl Network {
    fn new(material: &usd::Prim) -> Self {
        Network {
            material: material.clone(),
            names: BTreeMap::new(),
            order: Vec::new(),
        }
    }

    fn name_of(&mut self, shader: &usd::Prim) -> String {
        if let Some(n) = self.names.get(shader.path()) {
            return n.clone();
        }
        let rel = relative(shader.path(), self.material.path());
        let n: String = rel
            .chars()
            .map(|c| if c == '/' || c == '.' { '_' } else { c })
            .collect();
        self.names.insert(shader.path().clone(), n.clone());
        self.order.push(shader.clone());
        n
    }

    /// The shader output `attr` resolves to: (shader, output name), or the
    /// value-carrying attribute that answers instead (C++ `source_of`).
    fn source_of(
        &self,
        attr: &usd::Attribute,
    ) -> (Option<(usd::Prim, String)>, Option<usd::Attribute>) {
        let mut value = None;
        for s in value_producing(attr) {
            let p = s.prim();
            if is_output(s.name()) && is_a(&p, "Shader") {
                return (Some((p, base_name(s.name()).to_string())), value);
            }
            value = Some(s);
        }
        (None, value)
    }

    fn terminal(&mut self, output: &str) -> String {
        let attr = self.material.attribute(output);
        if !attr.is_defined().unwrap_or(false) {
            return String::new();
        }
        match self.source_of(&attr) {
            (Some((shader, _)), _) => self.name_of(&shader),
            _ => String::new(),
        }
    }

    fn json(&mut self) -> J {
        let mut list = Vec::new();
        let mut i = 0;
        while i < self.order.len() {
            let sh = self.order[i].clone();
            i += 1;
            let name = self.name_of(&sh);
            let mut inputs = Vec::new();
            for input in properties_in(&sh, "inputs:") {
                let mut e = Map::new();
                e.insert("name".into(), json!(base_name(input.name())));
                e.insert("type".into(), json!(shading_type(&input)));
                match self.source_of(&input) {
                    (Some((src, output)), _) => {
                        e.insert("node".into(), json!(self.name_of(&src)));
                        e.insert("output".into(), json!(output));
                    }
                    (None, value) => {
                        let Some(v) = value_json(value.as_ref().unwrap_or(&input)) else {
                            continue;
                        };
                        e.extend(v);
                    }
                }
                if input.has_color_space().unwrap_or(false) {
                    e.insert("colorspace".into(), json!(colour_space(&sh, Some(&input))));
                }
                inputs.push(J::Object(e));
            }
            let outputs: Vec<J> = properties_in(&sh, "outputs:")
                .iter()
                .map(|o| json!({"name": base_name(o.name()), "type": shading_type(o)}))
                .collect();
            list.push(json!({
                "name": name,
                "id": shader_id(&sh).unwrap_or_default(),
                "colorspace": colour_space(&sh, None),
                "inputs": inputs,
                "outputs": outputs,
            }));
        }
        J::Array(list)
    }
}

/// `path` relative to `root` ("NG/img"), as C++ `MakeRelativePath`.
fn relative(path: &sdf::Path, root: &sdf::Path) -> String {
    let p = path.to_string();
    let r = root.to_string();
    p.strip_prefix(&r)
        .map(|s| s.trim_start_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| if p == r { ".".into() } else { p.clone() })
}

/// A material's MaterialX network as it is (C++ `graph_json`): every
/// Shader (but Usd* ones) and NodeGraph below it, with direct connections.
fn graph_json(material: &usd::Prim) -> (J, String) {
    let stage = material.stage().clone();
    let root = material.path().clone();
    let source = |attr: &usd::Attribute| -> Option<J> {
        let (path, output, name) = connected_sources(attr, &stage).into_iter().next()?;
        Some(json!({
            "path": relative(&path, &root),
            "kind": if output { "output" } else { "input" },
            "name": name,
        }))
    };
    let mut list = Vec::new();
    let mut stack: Vec<usd::Prim> = material
        .filtered_children(usd::PrimPredicate::DEFAULT_PROXIES)
        .unwrap_or_default();
    stack.reverse();
    while let Some(prim) = stack.pop() {
        let mut kids = prim
            .filtered_children(usd::PrimPredicate::DEFAULT_PROXIES)
            .unwrap_or_default();
        kids.reverse();
        stack.extend(kids);
        let graph = is_a(&prim, "NodeGraph") && !is_a(&prim, "Material");
        let id = if is_a(&prim, "Shader") {
            shader_id(&prim)
        } else {
            None
        };
        if !graph && id.is_none() {
            continue;
        }
        let id = id.unwrap_or_default();
        if id.starts_with("Usd") {
            continue;
        }
        let mut e = Map::new();
        e.insert("path".into(), json!(relative(prim.path(), &root)));
        e.insert("graph".into(), json!(graph));
        e.insert("id".into(), json!(id));
        e.insert("colorspace".into(), json!(colour_space(&prim, None)));
        if let Ok(Some(vt::Value::Vec2f(p))) =
            prim.attribute("ui:nodegraph:node:pos").get::<vt::Value>()
        {
            e.insert("pos".into(), json!([num(p.x as f64), num(p.y as f64)]));
        }
        let mut inputs = Vec::new();
        for input in properties_in(&prim, "inputs:") {
            let mut entry = Map::new();
            entry.insert("name".into(), json!(base_name(input.name())));
            entry.insert("type".into(), json!(shading_type(&input)));
            if let Some(src) = source(&input) {
                entry.insert("source".into(), src);
            } else {
                let Some(v) = value_json(&input) else {
                    continue;
                };
                entry.extend(v);
            }
            if input.has_color_space().unwrap_or(false) {
                let cs = input
                    .color_space()
                    .ok()
                    .flatten()
                    .map(|t| t.as_str().to_string())
                    .unwrap_or_default();
                entry.insert("colorspace".into(), json!(cs));
            }
            inputs.push(J::Object(entry));
        }
        let mut outputs = Vec::new();
        for o in properties_in(&prim, "outputs:") {
            let mut entry = Map::new();
            entry.insert("name".into(), json!(base_name(o.name())));
            entry.insert("type".into(), json!(shading_type(&o)));
            if let Some(src) = source(&o) {
                entry.insert("source".into(), src);
            }
            outputs.push(J::Object(entry));
        }
        e.insert("inputs".into(), J::Array(inputs));
        e.insert("outputs".into(), J::Array(outputs));
        list.push(J::Object(e));
    }
    let terminal = connected_sources(&material.attribute("outputs:mtlx:surface"), &stage)
        .into_iter()
        .next()
        .map(|(p, _, _)| relative(&p, &root))
        .unwrap_or_default();
    (J::Array(list), terminal)
}

fn prim_name(prim: &usd::Prim) -> String {
    prim.path().name().unwrap_or_default().to_string()
}

/// The prims a walk visits below another: the default set (active,
/// defined, not abstract, through instances), except that an unloaded
/// payload prim is visited too, so it can stand in for what it leaves out.
fn children() -> usd::PrimPredicate {
    use usd::PrimStatus as S;
    usd::PrimPredicate::new(S::ACTIVE.union(S::DEFINED), S::ABSTRACT).with_instance_proxies(true)
}

/// A payload prim left out (unloaded) says so, with what it would fill
/// when the file says (its extentsHint).
fn unloaded_json(prim: &usd::Prim, s: &mut Map<String, J>) {
    if prim.is_loaded().unwrap_or(true) {
        return;
    }
    s.insert("unloaded".into(), json!(true));
    if let Ok(Some(vt::Value::Vec3fVec(hint))) = prim.attribute("extentsHint").get::<vt::Value>()
        && let [lo, hi, ..] = hint.as_slice()
    {
        s.insert(
            "extentsHint".into(),
            json!([
                [lo.x as f64, lo.y as f64, lo.z as f64],
                [hi.x as f64, hi.y as f64, hi.z as f64]
            ]),
        );
    }
}

/// Whether a layer authors payloads on the prim (C++ `HasAuthoredPayloads`).
/// An empty list (`payload = None`) is no payload, as in C++.
fn has_payloads(prim: &usd::Prim) -> bool {
    match prim.metadata::<vt::Value>("payload") {
        Ok(Some(vt::Value::PayloadListOp(op))) => !op.flatten().is_empty(),
        Ok(Some(vt::Value::Payload(_))) => true,
        _ => false,
    }
}
