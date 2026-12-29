//! The Intersect value node on the rig (NG-253): a ray from Origin along
//! Direction onto the mesh item wired to its `Mesh` input.
//!
//! It meets the surface as shown: the item's modelled mesh with its
//! subdivision, both sides, hidden polygons too. Mesh operations and
//! deformers aren't included, and the item stands where the document and
//! its own driven channels place it, before constraints, as the `world.*`
//! channels do (RG-63). *Provisional*: docs/questions/rig-intersect-node.md.
use crate::Scene;
use crate::animation::ChannelKey;
use crate::background_constraint::Background;
use crate::nodes::value_nodes::{MESH_INPUT, OUTPUT};
use crate::rig::Piece;
use crate::subdivision::SubdivisionSettings;
use glam::{DMat4, DVec3};
use std::sync::{Arc, Mutex};

/// The surfaces kept for the next evaluation, the last used first.
const KEPT: usize = 4;

struct Kept {
    /// The mesh's content stamp and its subdivision settings.
    stamp: u64,
    settings: SubdivisionSettings,
    surface: Arc<Background>,
}

/// The rig is worked out again on every frame of playback and of a drag, so
/// a mesh's search tree is built once for its content. It is in the item's
/// own space: moving the item keeps it.
static SURFACES: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

fn surface(item: &crate::Item) -> Option<Arc<Background>> {
    let stamp = item.mesh.stamp();
    let settings = item.subdivision.clone().unwrap_or_default();
    // A panic while it was held can't leave it half changed.
    let mut kept = SURFACES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = kept
        .iter()
        .position(|k| k.stamp == stamp && k.settings == settings)
    {
        let found = kept.remove(at);
        let surface = found.surface.clone();
        kept.insert(0, found);
        return Some(surface);
    }
    let surface = Arc::new(Background::of_item(item, DMat4::IDENTITY).ok()?);
    kept.insert(
        0,
        Kept {
            stamp,
            settings,
            surface: surface.clone(),
        },
    );
    kept.truncate(KEPT);
    Some(surface)
}

/// Where a ray meets a surface, in world space.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Meeting {
    distance: f64,
    point: DVec3,
    /// Faces the ray's start.
    normal: DVec3,
}

fn cast(scene: &Scene, mesh: u64, origin: DVec3, direction: DVec3) -> Option<Meeting> {
    let direction = direction.try_normalize()?;
    let item = scene.item(mesh)?;
    let world = scene.world_matrix(mesh).ok()?;
    let own = world.inverse();
    // An item scaled to nothing has no surface to meet.
    if !own.is_finite() || !origin.is_finite() {
        return None;
    }
    let along = own.transform_vector3(direction).try_normalize()?;
    let (_, hit) = surface(item)?.ray(own.transform_point3(origin), along, true)?;
    let point = world.transform_point3(hit.point);
    Some(Meeting {
        distance: (point - origin).length(),
        point,
        normal: own
            .transpose()
            .transform_vector3(hit.normal)
            .normalize_or_zero(),
    })
}

/// Every output of Intersect piece `p`; all 0 when the ray meets nothing.
/// `value` reads a wired number input.
pub(super) fn outputs(
    p: &Piece,
    value: &dyn Fn(&str) -> Option<f64>,
    scene: &Scene,
) -> Vec<(&'static str, f64)> {
    let read = |port: &str, setting: &str| value(port).unwrap_or_else(|| p.num(setting));
    let axes = |port: &str, setting: &str| {
        DVec3::from_array(
            ["X", "Y", "Z"].map(|c| read(&format!("{port}.{c}"), &format!("{setting}.{c}"))),
        )
    };
    let (origin, direction) = (axes("Origin", "origin"), axes("Direction", "direction"));
    let met = mesh_of(p).and_then(|mesh| cast(scene, mesh, origin, direction));
    let hit = f64::from(u8::from(met.is_some()));
    let at = met.unwrap_or(Meeting {
        distance: 0.,
        point: DVec3::ZERO,
        normal: DVec3::ZERO,
    });
    vec![
        (OUTPUT, hit),
        ("Distance", at.distance),
        ("Position.X", at.point.x),
        ("Position.Y", at.point.y),
        ("Position.Z", at.point.z),
        ("Normal.X", at.normal.x),
        ("Normal.Y", at.normal.y),
        ("Normal.Z", at.normal.z),
    ]
}

/// The mesh item wired to piece `p`.
fn mesh_of(p: &Piece) -> Option<u64> {
    let wired = p.names.get(&format!("in.{MESH_INPUT}"))?;
    Some(ChannelKey::parse(wired).ok()?.item)
}

/// The channels that place the wired mesh: whatever drives them runs first,
/// and a node that moves the mesh it reads is a loop.
pub(super) fn placing_channels(mesh: u64) -> impl Iterator<Item = ChannelKey> {
    ["pos", "rot", "scl"].into_iter().flat_map(move |group| {
        ["X", "Y", "Z"].map(|axis| ChannelKey::new(mesh, &format!("{group}.{axis}")))
    })
}
