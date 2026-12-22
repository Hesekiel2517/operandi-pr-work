//! The `operandi.shot.*`, `operandi.sequence.*`, `operandi.take.*`,
//! `operandi.look.*` commands: every edit is one undo step; picking the
//! selected row is view state.
use super::shot_activate::{self, locate, shot, shot_mut};
use super::shot_args::*;
use super::shot_list::{MAX_NOTE, MAX_ROWS, Sequence, Shot, Take};
use crate::{Command, Editor, Result, Scene};
use std::collections::BTreeMap;

/// Runs a shot list command; `Err` names an unknown one.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let handled = sequence_commands(e, name, a)?
        || shot_commands(e, name, a)?
        || shot_state_commands(e, name, a)?
        || take_commands(e, name, a)?
        || look_commands(e, name, a)?
        || super::clip_commands::run(e, name, a)?
        || super::shot_csv::run(e, name, a)?;
    if !handled {
        return Err(format!("Unknown command {name}"));
    }
    Ok(None)
}

fn sequence_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.sequence.add" => {
            let n = short_text(a, "name")?.unwrap_or_default();
            step(e, "Add Sequence", |s| add_sequence(s, &n).map(|_| ()))?;
        }
        "operandi.sequence.rename" => {
            let id = seq_arg(&e.scene, a)?;
            let n = short_text(a, "name")?
                .filter(|n| !n.is_empty())
                .ok_or("name is required")?;
            step(e, "Rename Sequence", |s| {
                seq_mut(s, id)?.name = n;
                Ok(())
            })?;
        }
        "operandi.sequence.delete" => {
            let id = seq_arg(&e.scene, a)?;
            leave_if_inside(e, |s| {
                let active = s.shots.active.as_ref().map(|a| a.shot);
                s.shots
                    .sequences
                    .iter()
                    .any(|q| q.id == id && q.shots.iter().any(|x| Some(x.id) == active))
            })?;
            step(e, "Delete Sequence", |s| {
                s.shots.sequences.retain(|q| q.id != id);
                Ok(())
            })?;
        }
        "operandi.sequence.set" => {
            let id = seq_arg(&e.scene, a)?;
            let camera = camera_arg(&e.scene, a)?;
            let look = look_option(&e.scene, a)?;
            let folded = opt_bool(a, "folded")?;
            step(e, "Edit Sequence", |s| {
                let q = seq_mut(s, id)?;
                if let Some(c) = camera {
                    q.camera = c;
                }
                if let Some((g, p)) = look {
                    match p {
                        Some(p) => q.looks.insert(g, p),
                        None => q.looks.remove(&g),
                    };
                }
                if let Some(f) = folded {
                    q.folded = f;
                }
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn seq_mut(s: &mut Scene, id: u64) -> Result<&mut Sequence> {
    s.shots
        .sequences
        .iter_mut()
        .find(|q| q.id == id)
        .ok_or_else(|| format!("No sequence {id}"))
}

pub(crate) fn add_sequence(s: &mut Scene, name: &str) -> Result<u64> {
    if s.shots.sequences.len() >= MAX_ROWS {
        return Err("Too many sequences".into());
    }
    let base = if name.is_empty() { "Sequence" } else { name };
    let name = free_name(base, |n| s.shots.sequences.iter().any(|q| q.name == n));
    let id = new_id(s)?;
    s.shots.sequences.push(Sequence {
        id,
        name,
        looks: BTreeMap::new(),
        camera: None,
        shots: Vec::new(),
        folded: false,
    });
    Ok(id)
}

/// `look:` and `option:` → (pass group, pass or `None` to clear).
fn look_option(scene: &Scene, a: &Args) -> Result<Option<(u64, Option<u64>)>> {
    if opt_text(a, "look").is_none() {
        return Ok(None);
    }
    let g = look_arg(scene, a)?;
    let opt = opt_text(a, "option").unwrap_or_default();
    if opt.trim().is_empty() || opt.trim().eq_ignore_ascii_case("none") {
        return Ok(Some((g, None)));
    }
    Ok(Some((g, Some(option_in(scene, g, &opt)?))))
}

/// `look:` as a pass group id or name.
pub(crate) fn look_arg(scene: &Scene, a: &Args) -> Result<u64> {
    let mut m = Args::new();
    m.insert("group".into(), a.get("look").cloned().unwrap_or_default());
    crate::render_passes::group_arg(scene, &m)
}

/// Pass `t` (id or name) of group `g`.
pub(crate) fn option_in(scene: &Scene, g: u64, t: &str) -> Result<u64> {
    let grp = scene.pass_group(g).ok_or("Look gone")?;
    let t = t.trim();
    grp.passes
        .iter()
        .find(|p| p.id.to_string() == t || p.name == t)
        .map(|p| p.id)
        .ok_or_else(|| format!("{} has no option {t}", grp.name))
}

/// Leaves the active shot first when `inside` says it is affected.
fn leave_if_inside(e: &mut Editor, inside: impl Fn(&Scene) -> bool) -> Result<()> {
    if e.scene.shots.active.is_some() && inside(&e.scene) {
        shot_activate::leave(e)?;
    }
    Ok(())
}

fn shot_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.shot.add" => {
            let code = short_text(a, "code")?.unwrap_or_default();
            let nm = short_text(a, "name")?.unwrap_or_default();
            let frames = frames_arg(a, "frames")?.flatten();
            let seq = match seq_arg(&e.scene, a) {
                Ok(q) => Some(q),
                Err(_) if opt_text(a, "sequence").is_none() => None,
                Err(err) => return Err(err),
            };
            step(e, "Add Shot", |s| {
                let q = match seq {
                    Some(q) => q,
                    None => add_sequence(s, "")?,
                };
                let id = add_shot(s, q, &code, &nm, frames)?;
                s.shots.current = Some(id);
                Ok(())
            })?;
        }
        "operandi.shot.delete" => {
            let id = shot_arg(&e.scene, a)?;
            leave_if_inside(e, |s| s.shots.active.as_ref().is_some_and(|x| x.shot == id))?;
            step(e, "Delete Shot", |s| {
                let (q, i) = locate(s, id).ok_or("shot gone")?;
                s.shots.sequences[q].shots.remove(i);
                if s.shots.current == Some(id) {
                    s.shots.current = None;
                }
                Ok(())
            })?;
        }
        "operandi.shot.duplicate" => {
            let id = shot_arg(&e.scene, a)?;
            step(e, "Duplicate Shot", |s| duplicate_shot(s, id))?;
        }
        "operandi.shot.move" => {
            let id = shot_arg(&e.scene, a)?;
            let to = seq_arg(&e.scene, a)?;
            let index = opt_f64(a, "index")?.map(|v| v.max(0.) as usize);
            step(e, "Move Shot", |s| move_shot(s, id, to, index))?;
        }
        "operandi.shot.set" => {
            let id = shot_arg(&e.scene, a)?;
            let edit = ShotEdit::read(&e.scene, a)?;
            step(e, "Edit Shot", |s| edit.apply(s, id))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub(crate) fn add_shot(
    s: &mut Scene,
    seq: u64,
    code: &str,
    name: &str,
    frames: Option<(i64, i64)>,
) -> Result<u64> {
    let count: usize = s.shots.sequences.iter().map(|q| q.shots.len()).sum();
    if count >= MAX_ROWS {
        return Err("Too many shots".into());
    }
    let code = if code.is_empty() {
        next_code(s)
    } else if find_shot(s, code).is_some() {
        return Err(format!("There is already a shot {code}"));
    } else {
        code.to_owned()
    };
    let id = new_id(s)?;
    let take = new_id(s)?;
    let shot = Shot {
        id,
        code,
        name: name.to_owned(),
        frames,
        camera: None,
        looks: BTreeMap::new(),
        skip: Vec::new(),
        note: String::new(),
        status: String::new(),
        render: true,
        extra: BTreeMap::new(),
        takes: vec![Take {
            id: take,
            name: "1".into(),
            note: String::new(),
            strips: Vec::new(),
            camera: None,
            frames: None,
            looks: BTreeMap::new(),
        }],
        active_take: take,
    };
    seq_mut(s, seq)?.shots.push(shot);
    Ok(id)
}

/// SH010, SH020, ... : the next free code in steps of 10.
fn next_code(s: &Scene) -> String {
    let mut n = 10;
    while find_shot(s, &format!("SH{n:03}")).is_some() {
        n += 10;
    }
    format!("SH{n:03}")
}

fn duplicate_shot(s: &mut Scene, id: u64) -> Result<()> {
    let (q, i) = locate(s, id).ok_or("shot gone")?;
    let mut copy = s.shots.sequences[q].shots[i].clone();
    copy.id = new_id(s)?;
    copy.code = free_name(&copy.code, |n| find_shot(s, n).is_some());
    let mut active = copy.active_take;
    for t in &mut copy.takes {
        let old = t.id;
        t.id = new_id(s)?;
        if old == copy.active_take {
            active = t.id;
        }
        for st in &mut t.strips {
            st.id = new_id(s)?;
        }
    }
    copy.active_take = active;
    let new = copy.id;
    s.shots.sequences[q].shots.insert(i + 1, copy);
    s.shots.current = Some(new);
    Ok(())
}

fn move_shot(s: &mut Scene, id: u64, to: u64, index: Option<usize>) -> Result<()> {
    let (q, i) = locate(s, id).ok_or("shot gone")?;
    let shot = s.shots.sequences[q].shots.remove(i);
    let dest = seq_mut(s, to)?;
    let at = index.unwrap_or(dest.shots.len()).min(dest.shots.len());
    dest.shots.insert(at, shot);
    Ok(())
}

/// The fields `operandi.shot.set` may change, read before the step.
struct ShotEdit {
    code: Option<String>,
    name: Option<String>,
    frames: Option<Option<(i64, i64)>>,
    camera: Option<Option<u64>>,
    note: Option<String>,
    status: Option<String>,
    render: Option<bool>,
    look: Option<(u64, Vec<u64>)>,
    extra: Option<(String, String)>,
}

impl ShotEdit {
    fn read(scene: &Scene, a: &Args) -> Result<ShotEdit> {
        let note = opt_text(a, "note");
        if note.as_ref().is_some_and(|n| n.len() > MAX_NOTE) {
            return Err("The note is too long".into());
        }
        let look = match opt_text(a, "look") {
            None => None,
            Some(_) => {
                let g = look_arg(scene, a)?;
                let opts = opt_text(a, "options").unwrap_or_default();
                let picks = opts
                    .split([',', '|'])
                    .filter(|t| !t.trim().is_empty() && !t.trim().eq_ignore_ascii_case("none"))
                    .map(|t| option_in(scene, g, t))
                    .collect::<Result<Vec<_>>>()?;
                Some((g, picks))
            }
        };
        let extra = match (short_text(a, "column")?, opt_text(a, "value")) {
            (Some(c), Some(v)) if !c.is_empty() => Some((c, v)),
            _ => None,
        };
        Ok(ShotEdit {
            code: short_text(a, "code")?,
            name: short_text(a, "name")?,
            frames: frames_arg(a, "frames")?,
            camera: camera_arg(scene, a)?,
            note,
            status: short_text(a, "status")?,
            render: opt_bool(a, "render")?,
            look,
            extra,
        })
    }

    fn apply(self, s: &mut Scene, id: u64) -> Result<()> {
        if let Some(c) = &self.code {
            if c.is_empty() {
                return Err("A shot needs a code".into());
            }
            if find_shot(s, c).is_some_and(|other| other != id) {
                return Err(format!("There is already a shot {c}"));
            }
        }
        let sh = shot_mut(s, id)?;
        if let Some(v) = self.code {
            sh.code = v;
        }
        if let Some(v) = self.name {
            sh.name = v;
        }
        if let Some(v) = self.frames {
            sh.frames = v;
        }
        if let Some(v) = self.camera {
            sh.camera = v;
        }
        if let Some(v) = self.note {
            sh.note = v;
        }
        if let Some(v) = self.status {
            sh.status = v;
        }
        if let Some(v) = self.render {
            sh.render = v;
        }
        if let Some((g, picks)) = self.look {
            if picks.is_empty() {
                sh.looks.remove(&g);
            } else {
                sh.looks.insert(g, picks);
            }
            sh.skip.clear();
        }
        if let Some((c, v)) = self.extra {
            if v.is_empty() {
                sh.extra.remove(&c);
            } else {
                sh.extra.insert(c, v);
            }
        }
        Ok(())
    }
}

fn shot_state_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.shot.current" => {
            let id = match opt_text(a, "shot") {
                Some(t) if t.trim().is_empty() || t.trim() == "none" => None,
                _ => Some(shot_arg(&e.scene, a)?),
            };
            // View state: not an undo step.
            e.scene.shots.current = id;
        }
        "operandi.shot.enter" => {
            let id = shot_arg(&e.scene, a)?;
            let take = match opt_text(a, "take") {
                Some(_) => Some(take_arg(&e.scene, a, id)?),
                None => None,
            };
            shot_activate::enter(e, id, take, &[])?;
        }
        "operandi.shot.leave" => shot_activate::leave(e)?,
        "operandi.shot.skip" => {
            let id = shot_arg(&e.scene, a)?;
            let combo = combo_arg(&e.scene, a, id)?;
            let skip = opt_bool(a, "skip")?.unwrap_or(true);
            step(e, "Skip Combination", |s| {
                let sh = shot_mut(s, id)?;
                sh.skip.retain(|c| *c != combo);
                if skip {
                    sh.skip.push(combo);
                }
                Ok(())
            })?;
        }
        "operandi.shot.template" => {
            let t = short_text(a, "template")?.unwrap_or_default();
            step(e, "Shot Name Template", |s| {
                s.shots.template = t;
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// `combo:"oak,studio"`: one option per matrix Look of the shot, in Look
/// column order.
fn combo_arg(scene: &Scene, a: &Args, id: u64) -> Result<Vec<u64>> {
    let sh = shot(scene, id).ok_or("shot gone")?;
    let looks = sh.matrix_looks(&scene.shots.looks);
    let text = req_text(a, "combo")?;
    let parts: Vec<&str> = text.split([',', '|']).map(str::trim).collect();
    if parts.len() != looks.len() {
        return Err(format!(
            "combo names one option for each of the shot's {} matrix Looks",
            looks.len()
        ));
    }
    looks
        .iter()
        .zip(parts)
        .map(|(g, p)| option_in(scene, *g, p))
        .collect()
}

fn take_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.take.add" => {
            let id = shot_arg(&e.scene, a)?;
            let from = take_arg(&e.scene, a, id)?;
            let copy = opt_bool(a, "copy")?.unwrap_or(true);
            step(e, "Add Take", |s| add_take(s, id, from, copy))?;
        }
        "operandi.take.delete" => {
            let id = shot_arg(&e.scene, a)?;
            let t = take_arg(&e.scene, a, id)?;
            leave_if_inside(e, |s| s.shots.active.as_ref().is_some_and(|x| x.take == t))?;
            step(e, "Delete Take", |s| {
                let sh = shot_mut(s, id)?;
                if sh.takes.len() == 1 {
                    return Err("A shot keeps at least one take".into());
                }
                sh.takes.retain(|k| k.id != t);
                if sh.active_take == t {
                    sh.active_take = sh.takes[0].id;
                }
                Ok(())
            })?;
        }
        "operandi.take.activate" => {
            let id = shot_arg(&e.scene, a)?;
            let t = take_arg(&e.scene, a, id)?;
            let inside = e.scene.shots.active.as_ref().is_some_and(|x| x.shot == id);
            step(e, "Activate Take", |s| {
                shot_mut(s, id)?.active_take = t;
                Ok(())
            })?;
            if inside {
                shot_activate::enter(e, id, Some(t), &[])?;
            }
        }
        "operandi.take.set" => {
            let id = shot_arg(&e.scene, a)?;
            let t = take_arg(&e.scene, a, id)?;
            let edit = TakeEdit::read(&e.scene, a)?;
            step(e, "Edit Take", |s| edit.apply(s, id, t))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn add_take(s: &mut Scene, id: u64, from: u64, copy: bool) -> Result<()> {
    let sh = shot(s, id).ok_or("shot gone")?;
    if sh.takes.len() >= MAX_ROWS {
        return Err("Too many takes".into());
    }
    let mut take = match (copy, sh.take(from)) {
        (true, Some(t)) => t.clone(),
        _ => Take {
            id: 0,
            name: String::new(),
            note: String::new(),
            strips: Vec::new(),
            camera: None,
            frames: None,
            looks: BTreeMap::new(),
        },
    };
    let n = (1..)
        .map(|n: usize| n.to_string())
        .find(|n| !sh.takes.iter().any(|t| &t.name == n))
        .unwrap_or_default();
    take.name = n;
    take.note.clear();
    take.id = new_id(s)?;
    for st in &mut take.strips {
        st.id = new_id(s)?;
    }
    let tid = take.id;
    let sh = shot_mut(s, id)?;
    sh.takes.push(take);
    sh.active_take = tid;
    Ok(())
}

struct TakeEdit {
    name: Option<String>,
    note: Option<String>,
    camera: Option<Option<u64>>,
    frames: Option<Option<(i64, i64)>>,
    look: Option<(u64, Option<u64>)>,
}

impl TakeEdit {
    fn read(scene: &Scene, a: &Args) -> Result<TakeEdit> {
        let note = opt_text(a, "note");
        if note.as_ref().is_some_and(|n| n.len() > MAX_NOTE) {
            return Err("The note is too long".into());
        }
        Ok(TakeEdit {
            name: short_text(a, "name")?.filter(|n| !n.is_empty()),
            note,
            camera: camera_arg(scene, a)?,
            frames: frames_arg(a, "frames")?,
            look: look_option(scene, a)?,
        })
    }
    fn apply(self, s: &mut Scene, id: u64, t: u64) -> Result<()> {
        let take = shot_mut(s, id)?.take_mut(t).ok_or("take gone")?;
        if let Some(v) = self.name {
            take.name = v;
        }
        if let Some(v) = self.note {
            take.note = v;
        }
        if let Some(v) = self.camera {
            take.camera = v;
        }
        if let Some(v) = self.frames {
            take.frames = v;
        }
        if let Some((g, p)) = self.look {
            match p {
                Some(p) => take.looks.insert(g, p),
                None => take.looks.remove(&g),
            };
        }
        Ok(())
    }
}

fn look_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.look.add" => {
            let g = look_arg(&e.scene, a)?;
            let at = opt_f64(a, "index")?.map(|v| v.max(0.) as usize);
            step(e, "Add Look", |s| {
                s.shots.looks.retain(|x| *x != g);
                let at = at.unwrap_or(s.shots.looks.len()).min(s.shots.looks.len());
                s.shots.looks.insert(at, g);
                Ok(())
            })?;
        }
        "operandi.look.remove" => {
            let g = look_arg(&e.scene, a)?;
            step(e, "Remove Look", |s| {
                s.shots.looks.retain(|x| *x != g);
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}
