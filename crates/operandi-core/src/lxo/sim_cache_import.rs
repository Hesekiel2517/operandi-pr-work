//! LXO import: a dynamics simulation that Modo cached with the scene,
//! played back as keys.
//!
//! When a scene is saved after a simulation, Modo keeps the result in
//! `BAKE` chunks: per simulated item and channel, the samples from one
//! frame after the simulation's start to its end. Each chunk is the item's
//! reference id, the sample count, the first sample's time in seconds, the
//! samples per second, the channel name, the value type and the samples.
//! For a rigid body the channels are `wposMatrix` (its world position) and
//! `wrotMatrix` (its world rotation), one 4×4 matrix per sample stored row
//! by row with the position in the last row (read straight into a glam
//! matrix, that is the same matrix column by column).
//!
//! Bodies that Operandi has an item for get position and rotation keys:
//! one at the frame before the first sample with the item's setup place,
//! then the samples, thinned as Bake to Keys thins a simulation of our own
//! (`physics_bake.rs`). Items that already carry transform keys (Modo's
//! kinematic bodies follow their keys) keep them. Other cached channels,
//! such as a soft body's points per frame (`mesh` with `VRTS` chunks), the
//! scene's time and the solver's state, are reported, not imported.
use super::Report;
use super::phase1::RawItem;
use super::wire::Reader;
use super::{Control, Result};
use crate::Scene;
use std::collections::BTreeMap;

/// The two rigid-body channels Modo caches, position and rotation.
const POSITION: &str = "wposMatrix";
const ROTATION: &str = "wrotMatrix";
/// Bytes in one cached 4×4 matrix of 32-bit floats.
const MATRIX_BYTES: usize = 64;

/// One cached channel of one item.
#[derive(Clone, Debug)]
pub(super) struct Bake {
    /// The first sample's time, seconds.
    pub(super) start: f64,
    /// Samples per second.
    pub(super) rate: f64,
    /// The matrices, 16 values each in file order.
    pub(super) matrices: Vec<[f64; 16]>,
}

/// The cached channels read from the file.
#[derive(Clone, Debug, Default)]
pub(super) struct SimCache {
    /// Matrix channels, by item reference id and channel name.
    pub(super) matrices: BTreeMap<(u32, String), Bake>,
    /// Cached channels that aren't rigid-body matrices, by channel name.
    pub(super) other: BTreeMap<String, usize>,
}

/// Reads one `BAKE` chunk into `cache`.
pub(super) fn read(r: &mut Reader<'_>, cache: &mut SimCache, c: &mut Control<'_>) -> Result<()> {
    let item = r.u32()?;
    let count = r.u32()? as usize;
    let start = r.f32()?;
    let rate = r.f32()?;
    let channel = r.string(c)?;
    let kind = r.string(c)?;
    let matrix = kind == "matrix4" && (channel == POSITION || channel == ROTATION);
    if !matrix {
        *cache.other.entry(channel).or_default() += 1;
        return Ok(());
    }
    if count > (r.data.len() - r.pos) / MATRIX_BYTES || rate.is_nan() || rate <= 0.0 {
        return Err(r.error("truncated_payload", "BAKE samples exceed the chunk"));
    }
    c.charge(count * size_of::<[f64; 16]>())?;
    let mut matrices = Vec::with_capacity(count);
    for _ in 0..count {
        let mut m = [0.0; 16];
        for v in &mut m {
            *v = r.f32()?;
        }
        matrices.push(m);
    }
    cache.matrices.insert(
        (item, channel),
        Bake {
            start,
            rate,
            matrices,
        },
    );
    Ok(())
}

/// One body's world placement per frame: the setup place at the frame
/// before the first sample, then each sample. `None` when the two
/// channels don't line up.
fn track(
    scene: &Scene,
    id: u64,
    position: &Bake,
    rotation: &Bake,
) -> Option<Vec<(i64, glam::DMat4)>> {
    use glam::{DMat4, DQuat};
    let same = position.matrices.len() == rotation.matrices.len()
        && position.start == rotation.start
        && position.rate == rotation.rate;
    if !same || position.matrices.is_empty() {
        return None;
    }
    let fps = scene.time.rate.as_f64();
    let frame = |k: usize| ((position.start + k as f64 / position.rate) * fps).round() as i64;
    let first = frame(0);
    let mut track = vec![(first - 1, scene.world_matrix(id).ok()?)];
    for (k, (p, r)) in position.matrices.iter().zip(&rotation.matrices).enumerate() {
        let at = DMat4::from_cols_array(p).w_axis.truncate();
        let turn = DQuat::from_mat4(&DMat4::from_cols_array(r)).normalize();
        let f = frame(k);
        if f > track.last()?.0 {
            track.push((f, DMat4::from_rotation_translation(turn, at)));
        }
    }
    Some(track)
}

/// Whether item `id` already has keys on a position or rotation channel.
fn keyed(scene: &Scene, id: u64) -> bool {
    scene
        .animation
        .channels
        .keys()
        .any(|k| k.item == id && matches!(k.transform_part(), Some(("pos" | "rot", _))))
}

/// Writes the cached rigid bodies of `cache` as keys.
pub(super) fn apply(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    cache: &SimCache,
    report: &mut Report,
) {
    if cfg!(not(feature = "physics")) {
        if !cache.matrices.is_empty() {
            report.omit("Modo simulation cache (this build has no physics)");
        }
        return;
    }
    let mut bodies = 0usize;
    let mut kept_keys = 0usize;
    let mut skipped = 0usize;
    let mut frames: Option<(i64, i64)> = None;
    for ((item, channel), position) in &cache.matrices {
        if channel != POSITION {
            continue;
        }
        let id = u64::from(*item) + 1;
        let is_item = items
            .get(item)
            .is_some_and(|i| super::phase1::scene_kind(&i.kind));
        let rotation = cache.matrices.get(&(*item, ROTATION.to_owned()));
        if !is_item || scene.item(id).is_none() {
            // Constraints and other Modo items Operandi keeps as records.
            continue;
        }
        if keyed(scene, id) {
            kept_keys += 1;
            continue;
        }
        let Some(track) = rotation.and_then(|r| track(scene, id, position, r)) else {
            skipped += 1;
            continue;
        };
        if !write(scene, id, &track) {
            skipped += 1;
            continue;
        }
        let (a, b) = (track[0].0, track[track.len() - 1].0);
        frames = Some(frames.map_or((a, b), |(x, y)| (x.min(a), y.max(b))));
        bodies += 1;
    }
    if let Some((a, b)) = frames {
        report.notes.push(format!(
            "Modo simulation cache: {bodies} bodies imported as position and rotation keys, frames {a} to {b}"
        ));
    }
    if kept_keys > 0 {
        report.notes.push(format!(
            "Modo simulation cache: {kept_keys} keyed bodies kept their own keys"
        ));
    }
    if skipped > 0 {
        report.omit(format!(
            "cached simulated bodies ({skipped}) that couldn't be read"
        ));
    }
    for (channel, n) in &cache.other {
        report.omissions.insert(
            format!("Modo simulation cache of {channel} not imported"),
            *n,
        );
    }
}

/// Writes `track` as item `id`'s keys; false when it can't.
#[cfg(feature = "physics")]
fn write(scene: &mut Scene, id: u64, track: &[(i64, glam::DMat4)]) -> bool {
    crate::physics_bake::bake_track(scene, id, track).is_ok()
}

/// Without the physics crate there is no Bake to Keys to write with
/// (`apply` reports the cache as not imported).
#[cfg(not(feature = "physics"))]
fn write(_scene: &mut Scene, _id: u64, _track: &[(i64, glam::DMat4)]) -> bool {
    false
}
