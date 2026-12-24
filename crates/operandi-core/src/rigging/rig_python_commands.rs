//! Python Expression commands (rig_python.rs): `operandi.rig.pythonAdd`
//! and `operandi.rig.pythonSet`. Wiring after that is the modifiers' own
//! (`operandi.rig.modifierSet`, the Schematic's wires, `operandi.rig.unwire`).
//!
//! Neither approves a script: `trust` takes an approval token, which only
//! this computer can make (the Schematic's script window, the bridge's `pyexpress_set`), so a
//! script that writes another script can't approve it.
use crate::animation::{self, ChannelKey};
use crate::rig::{Piece, UNBOUND_MODIFIER_ITEM};
use crate::rig_python::{DEFAULT_CODE, KIND, LABEL, MAX_CODE, MAX_INPUTS};
use crate::{Command, Editor, Scene};
use serde_json::{Map, Value};

type Args = Map<String, Value>;
type Out = Result<Option<Command>, String>;

fn text<'a>(a: &'a Args, name: &str) -> Result<Option<&'a str>, String> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(format!("{name} is text")),
    }
}

fn id(a: &Args, name: &str) -> Result<Option<u64>, String> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
            .map(Some)
            .ok_or_else(|| format!("{name} is an id")),
    }
}

/// `inputs:A=3:pos.X,B=` → (name, channel or `None` to unwire).
fn wires(a: &Args) -> Result<Vec<(String, Option<ChannelKey>)>, String> {
    let mut out = Vec::new();
    let Some(list) = text(a, "inputs")? else {
        return Ok(out);
    };
    for part in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (n, k) = part
            .split_once('=')
            .ok_or_else(|| format!("Inputs are name=item:channel, not {part}"))?;
        let n = n.trim();
        if n.is_empty() || !n.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Err(format!("Input names are letters, digits and _, not {n}"));
        }
        let k = k.trim();
        out.push((
            n.to_owned(),
            (!k.is_empty()).then(|| ChannelKey::parse(k)).transpose()?,
        ));
    }
    if out.iter().filter(|w| w.1.is_some()).count() > MAX_INPUTS {
        return Err(format!(
            "A Python Expression takes up to {MAX_INPUTS} inputs"
        ));
    }
    Ok(out)
}

fn check_channel(scene: &Scene, k: &ChannelKey) -> Result<(), String> {
    match animation::read(scene, k) {
        Some(_) => Ok(()),
        None => Err(format!("{}:{} isn't a number channel", k.item, k.channel)),
    }
}

/// Applies `code`, `trust`, `output` and `inputs` to `p`. New code without
/// a token un-approves it.
fn apply(p: &mut Piece, a: &Args, output: Option<&ChannelKey>) -> Result<(), String> {
    if let Some(code) = text(a, "code")? {
        if code.len() > MAX_CODE {
            return Err("A Python Expression's script is at most 1 MB".into());
        }
        if p.names.get("code").map(String::as_str) != Some(code) {
            p.names.remove("trust");
        }
        p.names.insert("code".into(), code.to_owned());
    }
    if let Some(t) = text(a, "trust")? {
        p.names.insert("trust".into(), t.to_owned());
    }
    if let Some(k) = output {
        p.item = k.item;
        p.names.insert("driven".into(), k.channel.clone());
    }
    for (n, k) in wires(a)? {
        match k {
            Some(k) => p
                .names
                .insert(format!("in.{n}"), format!("{}:{}", k.item, k.channel)),
            None => p.names.remove(&format!("in.{n}")),
        };
    }
    Ok(())
}

fn refuse_loops(e: &Editor) -> Result<(), String> {
    match crate::rig_eval::would_loop(&e.scene) {
        Some(message) => Err(message),
        None => Ok(()),
    }
}

fn checked_args(e: &Editor, a: &Args) -> Result<Option<ChannelKey>, String> {
    let output = text(a, "output")?.map(ChannelKey::parse).transpose()?;
    for (_, k) in wires(a)? {
        if let Some(k) = k {
            check_channel(&e.scene, &k)?;
        }
    }
    if let Some(k) = &output {
        check_channel(&e.scene, k)?;
    }
    Ok(output)
}

/// `operandi.rig.pythonAdd`: a new Python Expression, one undo step; its
/// id is the newest piece (`operandi.rig.query`).
fn add(e: &mut Editor, a: &Args) -> Out {
    let output = checked_args(e, a)?;
    let owner = match &output {
        Some(k) => k.item,
        None => id(a, "item")?
            .or(e.scene.selection.item)
            .unwrap_or(UNBOUND_MODIFIER_ITEM),
    };
    if owner != UNBOUND_MODIFIER_ITEM && e.scene.item(owner).is_none() {
        return Err(format!("No item {owner}"));
    }
    e.anim_step(&format!("Add {LABEL}"), |e| {
        if e.scene.next_id >= u64::MAX - 1 {
            return Err("Scene item/identity budget exhausted".into());
        }
        let piece = e.scene.next_id;
        e.scene.next_id += 1;
        let mut p = Piece::new(piece, KIND, owner, Vec::new());
        p.names.insert("code".into(), DEFAULT_CODE.into());
        apply(&mut p, a, output.as_ref())?;
        e.scene.animation.rig.pieces.push(p);
        refuse_loops(e)?;
        Ok(true)
    })?;
    Ok(None)
}

/// `operandi.rig.pythonSet`: a Python Expression's script, approval
/// token, output and inputs, one undo step.
fn set(e: &mut Editor, a: &Args) -> Out {
    let piece = id(a, "piece")?.ok_or("Give piece")?;
    match e.scene.animation.rig.piece(piece) {
        Some(p) if p.kind == KIND => {}
        Some(_) => return Err(format!("Piece {piece} isn't a {LABEL}")),
        None => return Err(format!("No rig piece {piece}")),
    }
    let output = checked_args(e, a)?;
    e.anim_step(&format!("Edit {LABEL}"), |e| {
        let p = e.scene.animation.rig.piece_mut(piece).expect("checked");
        let before = p.clone();
        apply(p, a, output.as_ref())?;
        let changed = *p != before;
        refuse_loops(e)?;
        Ok(changed)
    })?;
    Ok(None)
}

pub fn run(e: &mut Editor, name: &str, a: &Args) -> Out {
    match name {
        "operandi.rig.pythonAdd" => add(e, a),
        "operandi.rig.pythonSet" => set(e, a),
        _ => Err(format!("Unknown Python Expression command {name}")),
    }
}
