//! Item influences on a skin (MUSCLES stage 2, MU-60..66): any item with
//! a place can drive a bound mesh's points, next to its joints.
//!
//! - `operandi.skin.addInfluence` (MU-61): items join the skin with empty
//!   weight maps named after them. Needs Setup mode, like Bind.
//! - `operandi.skin.fillByDistance` (MU-62): an influence's weights from
//!   how near each point is; its share comes out of the other influences.
//! - `operandi.skin.removeInfluence` (MU-64): an influence leaves the
//!   skin and its share goes back to the others.
//!
//! Each is one undo step. The skin step itself (skin.rs) moves the points.
use crate::skin::{self, SkinValues};
use crate::skin_commands::{skin_op, write_skin};
use crate::{Command, Editor, Result, Scene};
use glam::DVec3;
use serde_json::{Map, Value};

type Args = Map<String, Value>;

pub const ADD_NEEDS_SETUP: &str = "Add Influence needs Setup mode. Turn on Setup and try again.";
pub const REMOVE_NEEDS_SETUP: &str =
    "Remove Influence needs Setup mode. Turn on Setup and try again.";

/// The least the other influences keep, together, at a point Fill by
/// Distance gives wholly to an item.
const TRACE: f64 = 1e-9;

/// Fill by Distance's Radius when none is given, in metres.
pub const DEFAULT_RADIUS: f64 = 0.1;

fn id_arg(a: &Args, name: &str) -> Result<Option<u64>> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("{name} is an id")),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("{name} is an id")),
        Some(_) => Err(format!("{name} is an id")),
    }
}

fn ids(a: &Args, name: &str) -> Result<Option<Vec<u64>>> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => Ok(Some(vec![
            n.as_u64().ok_or_else(|| format!("{name} are ids"))?,
        ])),
        Some(Value::String(s)) => s
            .split(',')
            .map(|p| p.trim().parse().map_err(|_| format!("{name} are ids")))
            .collect::<Result<Vec<u64>>>()
            .map(Some),
        Some(Value::Array(list)) => list
            .iter()
            .map(|v| v.as_u64().ok_or_else(|| format!("{name} are ids")))
            .collect::<Result<Vec<u64>>>()
            .map(Some),
        Some(_) => Err(format!("{name} are ids")),
    }
}

fn number(a: &Args, name: &str) -> Result<Option<f64>> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => Ok(n.as_f64()),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("{name} is a number of metres")),
        Some(_) => Err(format!("{name} is a number")),
    }
}

fn flag(a: &Args, name: &str, default: bool) -> Result<bool> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::String(s)) => crate::command_args::boolean(name, s),
        Some(_) => Err(format!("{name} must be true or false")),
    }
}

/// The bound mesh a command works on: `item`, else the last picked mesh
/// that has a skin (MU-61: the items first, then the skinned mesh).
fn bound_mesh(scene: &Scene, a: &Args) -> Result<u64> {
    if let Some(id) = id_arg(a, "item")? {
        skin_op(scene, id)?;
        return Ok(id);
    }
    scene
        .picked_items()
        .into_iter()
        .rev()
        .find(|&id| skin_op(scene, id).is_ok())
        .ok_or_else(|| "Select the items, then a bound mesh".into())
}

/// Whether `id` can be an influence: an item with a place.
fn can_drive(scene: &Scene, id: u64) -> Result<()> {
    match scene.item(id) {
        None => Err(format!("No item {id}")),
        Some(i) if i.environment.is_some() => {
            Err(format!("{} has no place, so it can't move a skin", i.name))
        }
        Some(_) => Ok(()),
    }
}

/// A weight map name for item `id` that no other influence of `v` uses.
fn map_name(scene: &Scene, v: &SkinValues, id: u64) -> String {
    let base = scene
        .item(id)
        .map(|i| i.name.clone())
        .unwrap_or_else(|| format!("ItemData {id}"));
    if !v.maps.contains(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|name| !v.maps.contains(name))
        .expect("a free name")
}

/// MU-61: adds `items` to mesh `mesh`'s skin, each with an empty weight
/// map named after it. Items already in it are left alone. Returns how
/// many joined.
pub fn add(scene: &mut Scene, mesh: u64, items: &[u64]) -> Result<usize> {
    let (op, mut v) = skin_op(scene, mesh)?;
    for &id in items {
        can_drive(scene, id)?;
        if id == mesh {
            return Err("A mesh can't be its own influence".into());
        }
    }
    let mut points = scene.item(mesh).ok_or("No mesh")?.mesh.open().clone();
    let mut added = 0;
    for &id in items {
        if v.joints.contains(&id) {
            continue;
        }
        let name = map_name(scene, &v, id);
        points
            .attributes
            .point_weights
            .entry(name.clone())
            .or_default();
        v.add(id, &name);
        // Its place now is its bind pose (SK-23).
        skin::ensure_setup_channels(scene, id);
        added += 1;
    }
    if added > 0 {
        scene.item_mut(mesh).ok_or("No mesh")?.mesh = points.into();
        write_skin(scene, mesh, op, &v)?;
    }
    Ok(added)
}

/// MU-62's fade: 1 at the item, 0 at `radius` and beyond, smooth between.
pub fn fade(distance: f64, radius: f64) -> f64 {
    if radius.is_nan() || radius <= 0. || distance >= radius {
        return 0.;
    }
    let t = (distance / radius).clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}

/// MU-62: influence `influence` of mesh `mesh`'s skin gets its weights
/// from distance: each point within `radius` of the item (both in their
/// setup pose) gets [`fade`], and the other influences' weights there are
/// scaled so the point still adds up to 100%. Points outside lose the
/// influence. Returns how many points it now holds.
pub fn fill_by_distance(
    scene: &mut Scene,
    mesh: u64,
    influence: u64,
    radius: f64,
) -> Result<usize> {
    if !radius.is_finite() || radius <= 0. {
        return Err("Radius must be above 0".into());
    }
    let (_, v) = skin_op(scene, mesh)?;
    let k = v
        .joints
        .iter()
        .position(|j| *j == influence)
        .ok_or_else(|| match scene.item(influence) {
            Some(i) => format!(
                "{} isn't an influence of this skin; use Add Influence",
                i.name
            ),
            None => format!("No item {influence}"),
        })?;
    let body = body(scene, influence)?;
    let world = skin::setup_world(scene, mesh)?;
    let mut points = scene.item(mesh).ok_or("No mesh")?.mesh.open().clone();
    let own = v.maps[k].clone();
    let mut mine = std::collections::BTreeMap::new();
    for (p, rest) in points.vertices.iter().enumerate() {
        let w = fade(body.distance(world.transform_point3(*rest), radius), radius);
        if w > 0. {
            mine.insert(p as u32, w);
        }
    }
    let maps = &mut points.attributes.point_weights;
    for (&p, &w) in &mine {
        let others: f64 = v
            .maps
            .iter()
            .filter(|m| **m != own)
            .filter_map(|m| maps.get(m).and_then(|m| m.get(&p)))
            .sum();
        if others > 0. {
            // Never quite to nothing: a trace of each stays, so taking
            // the influence out again (MU-64) can give the share back in
            // the same proportions.
            let scale = (1. - w).max(TRACE) / others;
            for m in v.maps.iter().filter(|m| **m != own) {
                if let Some(x) = maps.get_mut(m).and_then(|m| m.get_mut(&p)) {
                    *x *= scale;
                }
            }
        }
    }
    let count = mine.len();
    maps.insert(own, mine);
    scene.item_mut(mesh).ok_or("No mesh")?.mesh = points.into();
    Ok(count)
}

/// What Fill by Distance measures to, in the setup pose: an item's
/// origin; for a mesh, its edges, so a point beside any part of it is
/// near it; for a muscle, the line from its Start to its End (its mesh
/// is made by its Muscle step and its item usually sits at the world
/// origin, far from the body it shows).
enum Body {
    Point(DVec3),
    Lines {
        lines: Vec<(DVec3, DVec3)>,
        min: DVec3,
        max: DVec3,
    },
}

fn body(scene: &Scene, influence: u64) -> Result<Body> {
    let world = skin::setup_world(scene, influence)?;
    let item = scene.item(influence).ok_or("No such item")?;
    let lines: Vec<(DVec3, DVec3)> =
        if let Some((_, m)) = crate::muscle::muscle_op(scene, influence) {
            let end = |id: u64| {
                skin::setup_world(scene, id)
                    .ok()
                    .map(|w| w.transform_point3(DVec3::ZERO))
            };
            match (end(m.start), end(m.end)) {
                (Some(a), Some(b)) => {
                    let line = b - a;
                    vec![(a + line * m.offset_start, b - line * m.offset_end)]
                }
                _ => Vec::new(),
            }
        } else if item.is_mesh() {
            let mesh = item.mesh.open();
            let at = |v: u32| {
                mesh.vertices
                    .get(v as usize)
                    .map(|p| world.transform_point3(*p))
            };
            mesh.edges()
                .iter()
                .filter_map(|&(a, b)| Some((at(a)?, at(b)?)))
                .collect()
        } else {
            Vec::new()
        };
    if lines.is_empty() {
        return Ok(Body::Point(world.transform_point3(DVec3::ZERO)));
    }
    let (mut min, mut max) = (DVec3::MAX, DVec3::MIN);
    for (a, b) in &lines {
        min = min.min(*a).min(*b);
        max = max.max(*a).max(*b);
    }
    Ok(Body::Lines { lines, min, max })
}

impl Body {
    /// How far `p` is from the body; anything past `reach` may come back
    /// as infinitely far.
    fn distance(&self, p: DVec3, reach: f64) -> f64 {
        match self {
            Body::Point(at) => p.distance(*at),
            Body::Lines { lines, min, max } => {
                if p.cmplt(*min - reach).any() || p.cmpgt(*max + reach).any() {
                    return f64::INFINITY;
                }
                lines
                    .iter()
                    .map(|(a, b)| {
                        let ab = *b - *a;
                        let t = ((p - *a).dot(ab) / ab.length_squared().max(1e-18)).clamp(0., 1.);
                        p.distance_squared(*a + ab * t)
                    })
                    .fold(f64::INFINITY, f64::min)
                    .sqrt()
            }
        }
    }
}

/// MU-64: takes `influences` out of mesh `mesh`'s skin. Their weight maps
/// go too (unless `keep_maps`), and at every point they held the other
/// influences are scaled back up to 100%. Returns how many left.
pub fn remove(scene: &mut Scene, mesh: u64, influences: &[u64], keep_maps: bool) -> Result<usize> {
    let (op, mut v) = skin_op(scene, mesh)?;
    let mut points = scene.item(mesh).ok_or("No mesh")?.mesh.open().clone();
    let mut removed = 0;
    for &id in influences {
        let Some(k) = v.joints.iter().position(|j| *j == id) else {
            continue;
        };
        let own = v.maps.remove(k);
        v.joints.remove(k);
        v.enabled.remove(k);
        v.smooth.remove(k);
        removed += 1;
        let maps = &mut points.attributes.point_weights;
        let held: Vec<u32> = maps
            .get(&own)
            .map(|m| {
                m.iter()
                    .filter(|(_, w)| **w > 0.)
                    .map(|(p, _)| *p)
                    .collect()
            })
            .unwrap_or_default();
        if !keep_maps {
            maps.remove(&own);
        }
        for p in held {
            let total: f64 = v
                .maps
                .iter()
                .filter_map(|m| maps.get(m).and_then(|m| m.get(&p)))
                .sum();
            if total > 0. {
                for m in &v.maps {
                    if let Some(x) = maps.get_mut(m).and_then(|m| m.get_mut(&p)) {
                        *x /= total;
                    }
                }
            }
        }
    }
    if removed > 0 {
        scene.item_mut(mesh).ok_or("No mesh")?.mesh = points.into();
        write_skin(scene, mesh, op, &v)?;
    }
    Ok(removed)
}

/// The influences a command names: `name`, else the picked items other
/// than `mesh` (all of them for Add; only the skin's own otherwise).
fn named(scene: &Scene, a: &Args, name: &str, mesh: u64, in_skin: bool) -> Result<Vec<u64>> {
    if let Some(list) = ids(a, name)? {
        return Ok(list);
    }
    let v = skin_op(scene, mesh)?.1;
    Ok(scene
        .picked_items()
        .into_iter()
        .filter(|&id| id != mesh && (!in_skin || v.joints.contains(&id)))
        .collect())
}

/// The handler for `operandi.skin.addInfluence`, `fillByDistance` and
/// `removeInfluence`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let mesh = bound_mesh(&e.scene, a)?;
    match name {
        "operandi.skin.addInfluence" => {
            if !e.scene.animation.setup {
                return Err(ADD_NEEDS_SETUP.into());
            }
            let items = named(&e.scene, a, "items", mesh, false)?;
            if items.is_empty() {
                return Err("Select the items to add, then the bound mesh".into());
            }
            e.anim_step(
                "Add Influence",
                |e| Ok(add(&mut e.scene, mesh, &items)? > 0),
            )?;
        }
        "operandi.skin.fillByDistance" => {
            let radius = number(a, "radius")?.unwrap_or(DEFAULT_RADIUS);
            let items = named(&e.scene, a, "influences", mesh, true)?;
            if items.is_empty() {
                return Err("Select an influence of the skin, then the bound mesh".into());
            }
            e.anim_step("Fill by Distance", |e| {
                for &id in &items {
                    fill_by_distance(&mut e.scene, mesh, id, radius)?;
                }
                Ok(true)
            })?;
        }
        "operandi.skin.removeInfluence" => {
            if !e.scene.animation.setup {
                return Err(REMOVE_NEEDS_SETUP.into());
            }
            let keep = flag(a, "keepMaps", false)?;
            let items = named(&e.scene, a, "influences", mesh, true)?;
            if items.is_empty() {
                return Err("Select an influence of the skin, then the bound mesh".into());
            }
            e.anim_step("Remove Influence", |e| {
                Ok(remove(&mut e.scene, mesh, &items, keep)? > 0)
            })?;
        }
        _ => return Err(format!("Unknown influence command {name}")),
    }
    Ok(None)
}
