//! Entering and leaving a shot, and keeping clips in step with edits.
//!
//! Entering a shot (one undo step) activates the option each Look picks,
//! sets the render camera and the scene range, and compiles the take's
//! clip stack into the scene's animation (clip_stack.rs). What those
//! channels held before is kept in `Active::base`, and leaving puts it
//! back. While a shot is active, [`sync`] (run after every undo step)
//! moves key edits of the compiled channels back into the clip when the
//! stack is a single unchanged strip, or a strip in tweak mode.
use super::clip_stack::{self, Inputs};
use super::shot_list::{Active, BaseChannel, Before, CompiledChannel, Shot, Strip};
use crate::animation::{AnimChannel, ChannelKey};
use crate::{Editor, Result, Scene};
use std::collections::BTreeMap;

/// Runs `work` as one undo step called `label`; an error puts everything
/// back. Steps `work` records (pass switches) are folded into it.
pub(crate) fn as_one_step(
    e: &mut Editor,
    label: &str,
    work: impl FnOnce(&mut Editor) -> Result<()>,
) -> Result<()> {
    let before = e.scene.clone();
    let mark = e.history_mark();
    let quiet = e.anim.quiet;
    // Switching shots is not an edit to key (Auto Key stays out of it).
    e.anim.quiet = true;
    let run = work(e);
    e.anim.quiet = quiet;
    let n = e.steps_since(mark);
    let len = e.history.undo.len();
    e.history.undo.truncate(len - n);
    if let Err(err) = run {
        e.scene = before;
        return Err(err);
    }
    if e.scene != before {
        e.record(label.into(), before);
    }
    Ok(())
}

/// Where a shot lives: (sequence index, shot index).
pub fn locate(scene: &Scene, shot: u64) -> Option<(usize, usize)> {
    scene
        .shots
        .sequences
        .iter()
        .enumerate()
        .find_map(|(q, s)| s.shots.iter().position(|sh| sh.id == shot).map(|i| (q, i)))
}

pub fn shot(scene: &Scene, id: u64) -> Option<&Shot> {
    locate(scene, id).map(|(q, i)| &scene.shots.sequences[q].shots[i])
}

pub fn shot_mut(scene: &mut Scene, id: u64) -> Result<&mut Shot> {
    let (q, i) = locate(scene, id).ok_or_else(|| format!("No shot {id}"))?;
    Ok(&mut scene.shots.sequences[q].shots[i])
}

/// The option shot `id` (playing `take`) gives Look `look`: the take's
/// override, the shot's first pick, the sequence's default, or `None`.
pub fn look_pick(scene: &Scene, id: u64, take: u64, look: u64) -> Option<u64> {
    let (q, i) = locate(scene, id)?;
    let seq = &scene.shots.sequences[q];
    let sh = &seq.shots[i];
    sh.take(take)
        .and_then(|t| t.looks.get(&look).copied())
        .or_else(|| sh.looks.get(&look).and_then(|v| v.first().copied()))
        .or_else(|| seq.looks.get(&look).copied())
}

/// Whether the shot's pick for `look` comes from its sequence.
pub fn look_inherited(scene: &Scene, id: u64, take: u64, look: u64) -> bool {
    let Some(sh) = shot(scene, id) else {
        return false;
    };
    let own = sh.take(take).is_some_and(|t| t.looks.contains_key(&look))
        || sh.looks.get(&look).is_some_and(|v| !v.is_empty());
    !own && look_pick(scene, id, take, look).is_some()
}

/// The render camera the shot uses (take, shot, then sequence).
pub fn camera_of(scene: &Scene, id: u64, take: u64) -> Option<u64> {
    let (q, i) = locate(scene, id)?;
    let seq = &scene.shots.sequences[q];
    let sh = &seq.shots[i];
    sh.take(take)
        .and_then(|t| t.camera)
        .or(sh.camera)
        .or(seq.camera)
}

/// The frames the shot covers: take, shot, its strips, else `None`.
pub fn frames_of(scene: &Scene, id: u64, take: u64) -> Option<(i64, i64)> {
    let sh = shot(scene, id)?;
    let t = sh.take(take);
    t.and_then(|t| t.frames)
        .or(sh.frames)
        .or_else(|| t.and_then(|t| clip_stack::stack_range(&t.strips)))
}

/// The strips that play now: the tweaked strip alone, made plain, in
/// tweak mode; else the take's stack.
fn playing_strips(scene: &Scene, a: &Active) -> Vec<Strip> {
    let Some(take) = shot(scene, a.shot).and_then(|s| s.take(a.take)) else {
        return Vec::new();
    };
    match a
        .tweak
        .and_then(|id| take.strips.iter().find(|s| s.id == id))
    {
        Some(s) => {
            let mut p = Strip::new(s.id, s.clip, s.start, (s.src_in, s.src_out));
            p.bind = BTreeMap::new();
            vec![p]
        }
        None => take.strips.clone(),
    }
}

/// Enters shot `id` playing `take` (its active take when `None`), with
/// `combo` (Look → option) overriding the picks: one undo step.
pub fn enter(e: &mut Editor, id: u64, take: Option<u64>, combo: &[(u64, u64)]) -> Result<()> {
    let sh = shot(&e.scene, id).ok_or_else(|| format!("No shot {id}"))?;
    let take = take.unwrap_or(sh.active_take);
    if sh.take(take).is_none() {
        return Err(format!("Shot {} has no take {take}", sh.code));
    }
    let label = format!("Enter Shot {}", sh.code);
    as_one_step(e, &label, |e| enter_now(e, id, take, combo))
}

fn enter_now(e: &mut Editor, id: u64, take: u64, combo: &[(u64, u64)]) -> Result<()> {
    let keep_before = e.scene.shots.active.as_ref().and_then(|a| a.before.clone());
    leave_now(e)?;
    let looks = e.scene.shots.looks.clone();
    for g in looks {
        let pick = combo
            .iter()
            .find(|(l, _)| *l == g)
            .map(|(_, p)| *p)
            .or_else(|| look_pick(&e.scene, id, take, g));
        if let Some(p) = pick
            && e.scene
                .pass_group(g)
                .is_some_and(|grp| grp.pass(p).is_some())
        {
            crate::render_passes::activate(e, g, Some(p))?;
        }
    }
    let before = keep_before.unwrap_or(Before {
        start: e.scene.time.start,
        end: e.scene.time.end,
        camera: e.scene.render_camera(),
    });
    if let Some(cam) = camera_of(&e.scene, id, take) {
        e.scene.set_render_camera(cam)?;
    }
    if let Some((a, b)) = frames_of(&e.scene, id, take) {
        let rate = e.scene.time.rate;
        e.scene.time.start = rate.tick_of(a);
        e.scene.time.end = rate.tick_of(b.max(a));
        let now = e.scene.time.current;
        if now < e.scene.time.start || now > e.scene.time.end {
            e.scene.time.current = e.scene.time.start;
        }
    }
    let mut active = Active {
        shot: id,
        take,
        before: Some(before),
        ..Active::default()
    };
    apply_stack(&mut e.scene, &mut active)?;
    e.scene.shots.active = Some(active);
    e.scene.shots.current = Some(id);
    crate::animation::repose(&mut e.scene);
    Ok(())
}

/// Compiles the active take into the scene's animation, saving the base
/// of any channel it writes for the first time.
fn apply_stack(scene: &mut Scene, a: &mut Active) -> Result<()> {
    let strips = playing_strips(scene, a);
    let mut base: BTreeMap<ChannelKey, AnimChannel> = BTreeMap::new();
    for b in &a.base {
        if let Some(c) = &b.channel {
            base.insert(b.key.clone(), c.clone());
        }
    }
    let saved: Vec<ChannelKey> = a.base.iter().map(|b| b.key.clone()).collect();
    for (k, c) in &scene.animation.channels {
        if !saved.contains(k) {
            base.insert(k.clone(), c.clone());
        }
    }
    let range = frames_of(scene, a.shot, a.take)
        .or_else(|| clip_stack::stack_range(&strips))
        .unwrap_or((0, 0));
    // A channel with no curve under the stack starts from the clip's rest
    // value: the posed value would hold the previous compile's result.
    let rest = |k: &ChannelKey| {
        clip_rest(scene, &strips, k)
            .or_else(|| crate::animation::read(scene, k))
            .unwrap_or(0.)
    };
    let compiled = clip_stack::compile(
        &strips,
        &Inputs {
            rate: scene.time.rate,
            clips: &scene.shots.clips,
            base: &base,
            rest: &rest,
            range,
        },
    )?;
    // Channels the previous stack wrote but this one doesn't get their
    // base back.
    let old: Vec<ChannelKey> = a.compiled.iter().map(|c| c.key.clone()).collect();
    for k in old.iter().filter(|k| !compiled.contains_key(*k)) {
        restore_channel(scene, a, k);
    }
    for (k, curve) in &compiled {
        if !a.base.iter().any(|b| &b.key == k) {
            a.base.push(BaseChannel {
                key: k.clone(),
                channel: scene.animation.channels.get(k).cloned(),
            });
        }
        let rest = base
            .get(k)
            .map(|b| b.rest)
            .or_else(|| clip_rest(scene, &strips, k))
            .unwrap_or_else(|| crate::animation::read(scene, k).unwrap_or(0.));
        scene.animation.channels.insert(
            k.clone(),
            AnimChannel {
                curve: curve.clone(),
                rest,
            },
        );
    }
    a.compiled = compiled
        .into_iter()
        .map(|(key, curve)| CompiledChannel { key, curve })
        .collect();
    Ok(())
}

fn clip_rest(scene: &Scene, strips: &[Strip], k: &ChannelKey) -> Option<f64> {
    strips.iter().find_map(|s| {
        let clip = scene.shots.clips.iter().find(|c| c.id == s.clip)?;
        let back = s
            .bind
            .iter()
            .find(|(_, to)| **to == k.item)
            .map_or(k.item, |(from, _)| *from);
        clip.channel(&ChannelKey {
            item: back,
            channel: k.channel.clone(),
        })
        .map(|c| c.rest)
    })
}

fn restore_channel(scene: &mut Scene, a: &mut Active, k: &ChannelKey) {
    let Some(i) = a.base.iter().position(|b| &b.key == k) else {
        return;
    };
    let b = a.base.remove(i);
    match b.channel {
        Some(c) => {
            scene.animation.channels.insert(k.clone(), c);
        }
        None => {
            scene.animation.channels.remove(k);
        }
    }
}

/// Leaves the active shot: one undo step.
pub fn leave(e: &mut Editor) -> Result<()> {
    if e.scene.shots.active.is_none() {
        return Ok(());
    }
    as_one_step(e, "Leave Shot", leave_now)
}

pub(crate) fn leave_now(e: &mut Editor) -> Result<()> {
    let Some(mut a) = e.scene.shots.active.take() else {
        return Ok(());
    };
    let keys: Vec<ChannelKey> = a.base.iter().map(|b| b.key.clone()).collect();
    for k in &keys {
        restore_channel(&mut e.scene, &mut a, k);
    }
    if let Some(b) = a.before {
        e.scene.time.start = b.start;
        e.scene.time.end = b.end;
        if let Some(cam) = b.camera {
            let _ = e.scene.set_render_camera(cam);
        }
    }
    crate::animation::repose(&mut e.scene);
    Ok(())
}

/// Recompiles the active take after its strips or clips changed (inside
/// the caller's undo step).
pub fn recompile(scene: &mut Scene) -> Result<()> {
    let Some(mut a) = scene.shots.active.take() else {
        return Ok(());
    };
    let run = apply_stack(scene, &mut a);
    scene.shots.active = Some(a);
    crate::animation::repose(scene);
    run
}

/// Whether key edits in the active shot go back into a clip: tweak mode,
/// or a stack that is one unchanged strip.
pub fn edits_reach_clip(scene: &Scene) -> Option<Strip> {
    let a = scene.shots.active.as_ref()?;
    let strips = playing_strips(scene, a);
    let plain: Vec<&Strip> = strips.iter().filter(|s| !s.mute).collect();
    (plain.len() == 1 && plain[0].is_plain()).then(|| plain[0].clone())
}

/// Keeps the shot list in step with the scene; run after every undo step.
/// Drops references to deleted items, cameras and passes, and moves key
/// edits of the active shot's channels into its clip.
pub fn sync(scene: &mut Scene) {
    if scene.shots.is_default() {
        return;
    }
    prune(scene);
    let Some(strip) = edits_reach_clip(scene) else {
        return;
    };
    let Some(mut a) = scene.shots.active.take() else {
        return;
    };
    let rate = scene.time.rate;
    let Some(ci) = scene.shots.clips.iter().position(|c| c.id == strip.clip) else {
        scene.shots.active = Some(a);
        return;
    };
    // Edited or deleted compiled channels.
    for cc in &mut a.compiled {
        let now = scene
            .animation
            .channels
            .get(&cc.key)
            .map(|c| c.curve.clone());
        if now.as_ref() == Some(&cc.curve) {
            continue;
        }
        let clip = &mut scene.shots.clips[ci];
        match now {
            Some(curve) => {
                let back = clip_stack::unshift(&strip, &curve, rate);
                match clip.channels.iter_mut().find(|c| c.key == cc.key) {
                    Some(c) => c.channel.curve = back,
                    None => clip.channels.push(new_clip_channel(
                        scene_rest(&a.base, &cc.key),
                        &cc.key,
                        back,
                    )),
                }
                cc.curve = curve;
            }
            None => {
                clip.channels.retain(|c| c.key != cc.key);
            }
        }
    }
    a.compiled
        .retain(|cc| scene.animation.channels.contains_key(&cc.key));
    adopt_new_channels(scene, &mut a, &strip, ci);
    scene.shots.active = Some(a);
}

fn scene_rest(base: &[BaseChannel], k: &ChannelKey) -> f64 {
    base.iter()
        .find(|b| &b.key == k)
        .and_then(|b| b.channel.as_ref())
        .map_or(0., |c| c.rest)
}

fn new_clip_channel(
    rest: f64,
    k: &ChannelKey,
    curve: crate::anim_curve::Curve,
) -> super::shot_list::ClipChannel {
    super::shot_list::ClipChannel {
        key: k.clone(),
        channel: AnimChannel { curve, rest },
    }
}

/// Channels keyed for the first time while the shot is active, on items
/// the clip already moves, join the clip.
fn adopt_new_channels(scene: &mut Scene, a: &mut Active, strip: &Strip, ci: usize) {
    let items = scene.shots.clips[ci].items();
    let known: Vec<ChannelKey> = a.base.iter().map(|b| b.key.clone()).collect();
    let rate = scene.time.rate;
    let new: Vec<(ChannelKey, AnimChannel)> = scene
        .animation
        .channels
        .iter()
        .filter(|(k, _)| items.contains(&k.item) && !known.contains(k))
        .map(|(k, c)| (k.clone(), c.clone()))
        .collect();
    for (k, c) in new {
        let back = clip_stack::unshift(strip, &c.curve, rate);
        scene.shots.clips[ci]
            .channels
            .push(new_clip_channel(c.rest, &k, back));
        a.base.push(BaseChannel {
            key: k.clone(),
            channel: None,
        });
        a.compiled.push(CompiledChannel {
            key: k,
            curve: c.curve,
        });
    }
}

/// Removes references to things that are gone. Cheap when nothing is:
/// it runs after every undo step.
fn prune(scene: &mut Scene) {
    let passes: BTreeMap<u64, Vec<u64>> = scene
        .render_passes
        .groups
        .iter()
        .map(|g| (g.id, g.passes.iter().map(|p| p.id).collect()))
        .collect();
    let cameras: Vec<u64> = scene
        .items
        .iter()
        .filter(|i| i.camera.is_some())
        .map(|i| i.id)
        .collect();
    let active_gone = scene
        .shots
        .active
        .as_ref()
        .is_some_and(|a| locate(scene, a.shot).is_none());
    let pass_ok = |g: u64, p: u64| passes.get(&g).is_some_and(|v| v.contains(&p));
    let cam_ok = |c: &Option<u64>| c.filter(|c| cameras.contains(c));
    let shots = &mut scene.shots;
    shots.looks.retain(|g| passes.contains_key(g));
    let clips: Vec<u64> = shots.clips.iter().map(|c| c.id).collect();
    for q in &mut shots.sequences {
        q.looks.retain(|g, p| pass_ok(*g, *p));
        q.camera = cam_ok(&q.camera);
        for sh in &mut q.shots {
            sh.camera = cam_ok(&sh.camera);
            for (g, v) in sh.looks.iter_mut() {
                v.retain(|p| pass_ok(*g, *p));
            }
            sh.looks.retain(|_, v| !v.is_empty());
            for t in &mut sh.takes {
                t.camera = cam_ok(&t.camera);
                t.looks.retain(|g, p| pass_ok(*g, *p));
                t.strips.retain(|s| clips.contains(&s.clip));
            }
        }
    }
    if active_gone {
        shots.active = None;
    }
}
