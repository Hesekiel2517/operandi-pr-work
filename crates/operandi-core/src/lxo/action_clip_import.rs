//! LXO import: action layers beyond setup, scene and edit become clips of
//! the shot list, one shot each (provisional, SHOT-Q9 in
//! docs/SPECIFICATION_QUESTIONS.md).
//!
//! Such a layer is read with the same record format as the scene layer
//! (LXA-01..05): its keyed channels' curves become the clip's channels on
//! the same Operandi channels the scene layer's keys would land on. Each
//! clip gets a shot in a sequence "Actions" that plays it where its keys
//! are, and the file's render pass groups become the shot list's Looks so
//! the shots can pick them. The scene's own animation stays as the scene
//! layer had it: a shot only takes over when it is entered.
use super::actions::ExtraLayer;
use super::anim_import::target;
use super::envelope::{self, Interpolation};
use super::phase1::{Extras, RawItem};
use super::rig_import::Pieces;
use super::{Report, Result};
use crate::Scene;
use crate::animation::{self, AnimChannel};
use crate::shots::shot_list::{Clip, ClipChannel};
use crate::shots::{clip_commands, shot_commands};
use std::collections::BTreeMap;

/// The sequence the imported actions' shots go in.
const SEQUENCE: &str = "Actions";

/// Turns the file's extra action layers into clips and shots.
pub(super) fn apply(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    pieces: &Pieces,
    report: &mut Report,
) -> Result<()> {
    let mut made = 0usize;
    let mut skipped = 0usize;
    for layer in &extras.actions.extra {
        let channels = clip_channels(scene, items, extras, pieces, layer, &mut skipped);
        if channels.is_empty() {
            continue;
        }
        if add(scene, &layer.name, channels).is_err() {
            skipped += 1;
            continue;
        }
        made += 1;
    }
    if made > 0 {
        report.notes.push(format!(
            "{made} actions imported as clips, each with a shot in the shot list's \
             \"{SEQUENCE}\" sequence"
        ));
    }
    if skipped > 0 {
        report
            .omissions
            .insert("action keys with no Operandi equivalent not imported".into(), skipped);
    }
    Ok(())
}

/// The keyed channels of one layer as clip channels.
fn clip_channels(
    scene: &Scene,
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    pieces: &Pieces,
    layer: &ExtraLayer,
    skipped: &mut usize,
) -> Vec<ClipChannel> {
    let rate = scene.time.rate;
    let mut out = Vec::new();
    for (item, records) in &layer.layer.records {
        for (name, record) in records {
            let Some(env) = record.envelope.and_then(|e| extras.envelopes.get(&e)) else {
                continue;
            };
            let Some(key) = target(items, Some(pieces), *item, name) else {
                *skipped += 1;
                continue;
            };
            let Some(now) = animation::read(scene, &key) else {
                *skipped += 1;
                continue;
            };
            let (curve, _) = envelope::to_curve(env, Interpolation::of_type(record.ty), rate);
            // The scene's own rest value when it keys the channel too, so
            // add and subtract strips offset from the same place.
            let rest = scene
                .animation
                .channels
                .get(&key)
                .map_or(now, |c| c.rest);
            out.push(ClipChannel {
                key,
                channel: AnimChannel { curve, rest },
            });
        }
    }
    out
}

/// A clip named after the layer, and a shot playing it at its own frames.
fn add(scene: &mut Scene, name: &str, channels: Vec<ClipChannel>) -> crate::Result<()> {
    let id = crate::shots::shot_args::new_id(scene)?;
    let clip = Clip {
        id,
        name: name.to_owned(),
        channels,
    };
    let rate = scene.time.rate;
    let (a, b) = clip.extent(rate).unwrap_or((0., 0.));
    scene.shots.clips.push(clip);
    let seq = match scene.shots.sequences.iter().find(|q| q.name == SEQUENCE) {
        Some(q) => q.id,
        None => shot_commands::add_sequence(scene, SEQUENCE)?,
    };
    let frames = Some((a.floor() as i64, b.ceil() as i64));
    let shot = shot_commands::add_shot(scene, seq, "", name, frames)?;
    let take = crate::shots::shot_activate::shot(scene, shot)
        .map(|s| s.active_take)
        .ok_or("shot gone")?;
    clip_commands::add_strip(scene, shot, take, id, a, Some(0))?;
    Ok(())
}

/// After the render passes are in: every pass group becomes a Look when
/// the import made shots, so they can pick passes.
pub(super) fn looks(scene: &mut Scene) {
    if scene.shots.sequences.is_empty() {
        return;
    }
    let groups: Vec<u64> = scene.render_passes.groups.iter().map(|g| g.id).collect();
    for g in groups {
        if !scene.shots.looks.contains(&g) {
            scene.shots.looks.push(g);
        }
    }
}
