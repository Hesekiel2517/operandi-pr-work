//! The Auto Rig's retargeting commands (ACS3 port phase 3; ACS-00: each
//! is a named command the MCP bridge reaches). After ACS3's
//! `rs_cmd_rig_retarget.py` (Initialize, Add Links, Clear Links, Bake,
//! Reduce Keys, Clean Up, the retarget map file), by Lukasz Pazera, MIT
//! (LICENSES/MIT-AutoCharacterSystem.txt). Every edit is one undo step.
//! See acs3_retarget.rs.
use crate::character_rig::CharacterRig;
use crate::character_rig_commands::{NO_RIG, controller_arg, flag, id_arg, num, target_rig, text};
use crate::rigging::acs3_retarget::{self as rt, Link, Retarget};
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value, json};
use std::path::Path;

type Args = Map<String, Value>;

/// The refusal when a rig has no source skeleton yet.
const NO_SOURCE: &str = "Pick the source skeleton first (Retarget ▸ Initialize)";

/// Largest retarget map file read (it lists a few dozen names).
const MAX_MAP_BYTES: u64 = 1 << 20;

/// The rig `a` names, which must have controllers (Build Skeleton).
fn built_rig(scene: &Scene, a: &Args) -> Result<CharacterRig> {
    let root = target_rig(scene, a)?;
    let rig = scene.character_rig(root).ok_or(NO_RIG)?.clone();
    if !rig.is_acs3() || rig.controllers.is_empty() {
        return Err(
            "Retargeting needs an ACS3 Biped with its skeleton built (Build Skeleton)".into(),
        );
    }
    Ok(rig)
}

fn retarget_of(rig: &CharacterRig) -> Result<Retarget> {
    rig.retarget.clone().ok_or_else(|| NO_SOURCE.into())
}

fn set_retarget(scene: &mut Scene, root: u64, r: Option<Retarget>) -> Result<()> {
    scene.character_rig_mut(root).ok_or(NO_RIG)?.retarget = r;
    Ok(())
}

/// The source root `a` names (`source`, default the selected item); it
/// must be outside the rig.
fn source_arg(scene: &Scene, rig: &CharacterRig, a: &Args) -> Result<u64> {
    let id = match id_arg(a, "source")? {
        Some(id) => id,
        None => scene
            .selection
            .item
            .ok_or("Select the source skeleton's root, or give source")?,
    };
    if scene.item(id).is_none() {
        return Err(format!("No item {id}"));
    }
    if rig.owns(id)
        || scene
            .character_rig_of(id)
            .is_some_and(|c| c.root == rig.root)
    {
        return Err("The source skeleton must be another skeleton, not this rig".into());
    }
    Ok(id)
}

/// Runs the retarget commands; None for other names.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.acs.retargetInit" => {
            let rig = built_rig(&e.scene, a)?;
            let source = source_arg(&e.scene, &rig, a)?;
            let auto = flag(a, "autoLink")?.unwrap_or(true);
            e.anim_step("Initialize Retargeting", |e| {
                let links = if auto {
                    rt::auto_links(&e.scene, &rig, source)
                } else {
                    Vec::new()
                };
                set_retarget(&mut e.scene, rig.root, Some(Retarget { source, links }))?;
                Ok(true)
            })?;
        }
        "operandi.acs.retargetAutoLink" => {
            let rig = built_rig(&e.scene, a)?;
            let r = retarget_of(&rig)?;
            e.anim_step("Auto Link", |e| {
                let links = rt::auto_links(&e.scene, &rig, r.source);
                let changed = links != r.links;
                set_retarget(&mut e.scene, rig.root, Some(Retarget { links, ..r }))?;
                Ok(changed)
            })?;
        }
        "operandi.acs.retargetLink" => link(e, a)?,
        "operandi.acs.retargetClearLinks" => {
            let rig = built_rig(&e.scene, a)?;
            let r = retarget_of(&rig)?;
            e.anim_step("Clear Links", |e| {
                let changed = !r.links.is_empty();
                let cleared = Retarget {
                    links: Vec::new(),
                    ..r
                };
                set_retarget(&mut e.scene, rig.root, Some(cleared))?;
                Ok(changed)
            })?;
        }
        "operandi.acs.retargetBake" => bake(e, a)?,
        "operandi.acs.retargetReduceKeys" => {
            let rig = built_rig(&e.scene, a)?;
            let r = retarget_of(&rig)?;
            let tolerance = num(a, "tolerance")?.unwrap_or(rt::REDUCE_TOLERANCE);
            if tolerance < 0. {
                return Err("tolerance can't be negative".into());
            }
            e.anim_step("Reduce Keys", |e| {
                let channels = rt::baked_channels(&e.scene, &rig, &r);
                Ok(rt::reduce_keys(&mut e.scene, &channels, tolerance) > 0)
            })?;
        }
        "operandi.acs.retargetCleanUp" => {
            let rig = built_rig(&e.scene, a)?;
            e.anim_step("Clean Up Retargeting", |e| {
                set_retarget(&mut e.scene, rig.root, None)?;
                Ok(rig.retarget.is_some())
            })?;
        }
        "operandi.acs.retargetMapSave" => {
            let rig = built_rig(&e.scene, a)?;
            let r = retarget_of(&rig)?;
            let path = text(a, "filename").ok_or("Give filename")?;
            save_map(&e.scene, &r, Path::new(path))?;
        }
        "operandi.acs.retargetMapLoad" => {
            let rig = built_rig(&e.scene, a)?;
            let r = retarget_of(&rig)?;
            let path = text(a, "filename").ok_or("Give filename")?;
            let links = load_map(&e.scene, &rig, &r, Path::new(path))?;
            e.anim_step("Load Retarget Map", |e| {
                set_retarget(&mut e.scene, rig.root, Some(Retarget { links, ..r }))?;
                Ok(true)
            })?;
        }
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}

/// `operandi.acs.retargetLink`: links one controller to a source joint,
/// or unlinks it (`source:none`). A source joint drives one controller,
/// so its old link goes (ACS3 `_setLink`).
fn link(e: &mut Editor, a: &Args) -> Result<()> {
    let rig = built_rig(&e.scene, a)?;
    let r = retarget_of(&rig)?;
    let ctrl = controller_arg(&e.scene, rig.root, a)?;
    let role = rig.role_of(ctrl).ok_or("Not a controller")?.to_string();
    if !rt::linkable_roles().contains(&role.as_str()) {
        return Err(format!(
            "{role} can't take a link; these can: {}",
            rt::linkable_roles().join(", ")
        ));
    }
    let source = match a.get("source") {
        Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("none") => None,
        _ => Some(source_arg(&e.scene, &rig, a)?),
    };
    if let Some(s) = source
        && !rt::hierarchy(&e.scene, r.source).contains(&s)
    {
        return Err(format!("{s} isn't in the source skeleton"));
    }
    e.anim_step("Link Controller", |e| {
        let mut links: Vec<Link> = r
            .links
            .iter()
            .filter(|l| l.role != role && Some(l.source) != source)
            .cloned()
            .collect();
        if let Some(source) = source {
            links.push(Link {
                role: role.clone(),
                source,
            });
        }
        let changed = links != r.links;
        set_retarget(&mut e.scene, rig.root, Some(Retarget { links, ..r }))?;
        Ok(changed)
    })
}

/// Longest bake, in frames (as the timeline's Bake).
const MAX_BAKE_FRAMES: i64 = 100_000;

/// `operandi.acs.retargetBake`: keys the linked controllers on every
/// frame from `from` to `to` (default the current range); the arms and
/// legs go to FK, which the bake keys.
fn bake(e: &mut Editor, a: &Args) -> Result<()> {
    let rig = built_rig(&e.scene, a)?;
    let r = retarget_of(&rig)?;
    let rate = e.scene.time.rate;
    let (ra, rb) = crate::animation::current_range(&e.scene);
    let first = match num(a, "from")? {
        Some(f) => f.round() as i64,
        None => crate::animation::frames(rate, ra).ceil() as i64,
    };
    let last = match num(a, "to")? {
        Some(f) => f.round() as i64,
        None => crate::animation::frames(rate, rb).floor() as i64,
    };
    if last < first {
        return Err("to comes before from".into());
    }
    if last - first > MAX_BAKE_FRAMES {
        return Err("The range is too long to bake".into());
    }
    let how = match text(a, "solve").unwrap_or("fullBody") {
        "fullBody" => rt::Solve::FullBody,
        "rotations" => rt::Solve::Rotations,
        other => return Err(format!("solve is fullBody or rotations, not {other}")),
    };
    e.anim_step("Bake Retargeting", |e| {
        for limb in ["arm.L", "arm.R", "leg.L", "leg.R"] {
            if let Some(limb) = crate::acs3_ikfk::parse_limb(limb)
                && crate::acs3_ikfk::amount(&e.scene, &rig, limb).is_some()
            {
                crate::acs3_ikfk::set_amount(&mut e.scene, &rig, limb, 0.)?;
            }
        }
        let baked = rt::solve(&e.scene, &rig, &r, (first, last), how)?;
        rt::write_keys(&mut e.scene, &baked)?;
        Ok(true)
    })
}

/// Saves the links as a map file: controller role → source joint name.
fn save_map(scene: &Scene, r: &Retarget, path: &Path) -> Result<()> {
    let links: Map<String, Value> = r
        .links
        .iter()
        .filter_map(|l| {
            let name = scene.item(l.source)?.name.clone();
            Some((l.role.clone(), Value::String(name)))
        })
        .collect();
    let data = json!({ "operandiRetargetMap": 1, "links": links });
    let bytes = serde_json::to_vec_pretty(&data).map_err(|e| e.to_string())?;
    operandi_files::write_atomic(path, &bytes)
}

/// Reads a map file into links onto the current source skeleton, matching
/// joint names exactly (then by ACS3's name key).
fn load_map(scene: &Scene, rig: &CharacterRig, r: &Retarget, path: &Path) -> Result<Vec<Link>> {
    let bytes = operandi_files::read_whole(path, MAX_MAP_BYTES)?;
    let data: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("Not a retarget map: {e}"))?;
    let links = data
        .get("links")
        .and_then(Value::as_object)
        .ok_or("Not a retarget map: no links")?;
    let joints = rt::hierarchy(scene, r.source);
    let find = |name: &str| {
        let by = |f: &dyn Fn(&str) -> bool| {
            joints
                .iter()
                .copied()
                .find(|id| scene.item(*id).is_some_and(|i| f(&i.name)))
        };
        by(&|n| n == name).or_else(|| {
            let key = rt::source_key(name);
            by(&|n| rt::source_key(n) == key)
        })
    };
    let mut out = Vec::new();
    for (role, name) in links {
        let Some(name) = name.as_str() else { continue };
        if rig.controller(role).is_none() || !rt::linkable_roles().contains(&role.as_str()) {
            continue;
        }
        if let Some(source) = find(name)
            && !out.iter().any(|l: &Link| l.source == source)
        {
            out.push(Link {
                role: role.clone(),
                source,
            });
        }
    }
    Ok(out)
}
