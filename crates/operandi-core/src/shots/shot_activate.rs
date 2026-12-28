//! Entering and leaving a shot.
//!
//! Entering a shot (one undo step) activates the pass it picks in each
//! pass group column, renders through its camera (over the render camera's
//! own keys, actions and passes, which stay as they are) and makes its
//! frames the scene range. Nothing else changes: a shot only picks. Leaving
//! puts the range back and lets go of the camera; the passes stay as they are, as
//! after any pass switch.
use super::shot_list::{Active, Before, Shot};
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

pub fn shot(scene: &Scene, id: u64) -> Option<&Shot> {
    scene.shots.shot(id)
}

/// The pass shot `id` picks in group `g` (its first pick), if any.
pub fn pass_pick(scene: &Scene, id: u64, g: u64) -> Option<u64> {
    shot(scene, id)?.passes.get(&g)?.first().copied()
}

/// Enters shot `id`, with `combo` (group → pass) overriding its picks:
/// one undo step.
pub fn enter(e: &mut Editor, id: u64, combo: &[(u64, u64)]) -> Result<()> {
    let sh = shot(&e.scene, id).ok_or_else(|| format!("No shot {id}"))?;
    let label = format!("Enter Shot {}", sh.code);
    as_one_step(e, &label, |e| enter_now(e, id, combo))
}

fn enter_now(e: &mut Editor, id: u64, combo: &[(u64, u64)]) -> Result<()> {
    // Switching from shot to shot keeps what the first one replaced.
    let kept = e.scene.shots.active.take().and_then(|a| a.before);
    let before = kept.unwrap_or(Before {
        start: e.scene.time.start,
        end: e.scene.time.end,
        camera: None,
    });
    restore(&mut e.scene, &before)?;
    for g in e.scene.shots.groups.clone() {
        let pick = combo
            .iter()
            .find(|(l, _)| *l == g)
            .map(|(_, p)| *p)
            .or_else(|| pass_pick(&e.scene, id, g));
        if let Some(p) = pick
            && e.scene
                .pass_group(g)
                .is_some_and(|grp| grp.pass(p).is_some())
        {
            crate::render_passes::activate(e, g, Some(p))?;
        }
    }
    let sh = shot(&e.scene, id).ok_or("shot gone")?;
    let (camera, frames) = (sh.camera, sh.frames);
    if let Some(cam) = camera
        && e.scene.item(cam).is_none_or(|i| i.camera.is_none())
    {
        return Err("Choose a camera".into());
    }
    if let Some((a, b)) = frames {
        set_range(&mut e.scene, a, b);
    }
    e.scene.shots.active = Some(Active {
        shot: id,
        // An older file's render camera went back above; it is done with.
        before: Some(Before {
            camera: None,
            ..before
        }),
        camera,
    });
    e.scene.shots.current = Some(id);
    Ok(())
}

/// The scene range `a`..`b`, with the current time inside it.
fn set_range(scene: &mut Scene, a: i64, b: i64) {
    let rate = scene.time.rate;
    scene.time.start = rate.tick_of(a);
    scene.time.end = rate.tick_of(b.max(a));
    let now = scene.time.current;
    if now < scene.time.start || now > scene.time.end {
        scene.time.current = scene.time.start;
    }
}

/// Puts back the range and render camera `b` holds.
fn restore(scene: &mut Scene, b: &Before) -> Result<()> {
    scene.time.start = b.start;
    scene.time.end = b.end;
    let now = scene.time.current;
    scene.time.current = now.clamp(b.start, b.end.max(b.start));
    if let Some(cam) = b.camera
        && scene.item(cam).is_some_and(|i| i.camera.is_some())
    {
        scene.set_render_camera(cam)?;
    }
    Ok(())
}

/// Leaves the entered shot: one undo step.
pub fn leave(e: &mut Editor) -> Result<()> {
    if e.scene.shots.active.is_none() {
        return Ok(());
    }
    as_one_step(e, "Leave Shot", |e| leave_now(&mut e.scene))
}

/// Leaves the entered shot inside another step.
pub(crate) fn leave_now(scene: &mut Scene) -> Result<()> {
    match scene.shots.active.take().and_then(|a| a.before) {
        Some(b) => restore(scene, &b),
        None => Ok(()),
    }
}

/// Keeps the shot list in step with the scene; run after every undo step.
/// Drops references to deleted cameras, pass groups and passes. Cheap
/// when nothing is gone.
pub fn sync(scene: &mut Scene) {
    if scene.shots.is_default() {
        return;
    }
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
    let shots = &mut scene.shots;
    let active_gone = shots
        .active
        .as_ref()
        .is_some_and(|a| shots.shot(a.shot).is_none());
    if active_gone {
        shots.active = None;
    }
    if shots.current.is_some_and(|c| shots.shot(c).is_none()) {
        shots.current = None;
    }
    let pass_ok = |g: u64, p: u64| passes.get(&g).is_some_and(|v| v.contains(&p));
    shots.groups.retain(|g| passes.contains_key(g));
    for sh in &mut shots.shots {
        sh.camera = sh.camera.filter(|c| cameras.contains(c));
        for (g, v) in sh.passes.iter_mut() {
            v.retain(|p| pass_ok(*g, *p));
        }
        sh.passes.retain(|_, v| !v.is_empty());
        let shown = sh.multi_groups(&shots.groups);
        sh.skip.retain(|c| {
            c.len() == shown.len() && c.iter().zip(&shown).all(|(p, g)| sh.passes[g].contains(p))
        });
    }
}
