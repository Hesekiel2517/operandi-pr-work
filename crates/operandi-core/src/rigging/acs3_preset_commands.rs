//! The Auto Rig's preset commands (ACS3 port phase 3; ACS-00: reachable
//! over MCP): save a Guide, Pose or Action preset, and load one onto a
//! rig, one undo step. After ACS3's `rs.rig.savePreset` and
//! `rs.rig.applyPreset` by Lukasz Pazera, MIT
//! (LICENSES/MIT-AutoCharacterSystem.txt). See acs3_presets.rs.
use crate::character_rig_commands::{NO_RIG, setup_step, target_rig, text};
use crate::rigging::acs3_lxp_presets;
use crate::rigging::acs3_presets::{self as presets, Kind};
use crate::{Command, Editor, Result};
use serde_json::{Map, Value};
use std::path::Path;

type Args = Map<String, Value>;

/// Runs the preset commands.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let root = target_rig(&e.scene, a)?;
    let rig = e.scene.character_rig(root).ok_or(NO_RIG)?.clone();
    if !rig.is_acs3() {
        return Err("Auto Rig presets work on ACS3 Bipeds".into());
    }
    let path = text(a, "filename").ok_or("Give filename")?;
    let path = Path::new(path);
    match name {
        "operandi.acs.presetSave" => {
            let kind = text(a, "kind").ok_or("Give kind: guide, pose, action or rig")?;
            let kind = Kind::parse(kind)
                .ok_or_else(|| format!("kind is guide, pose, action or rig, not {kind}"))?;
            if !matches!(kind, Kind::Guide | Kind::Rig) && rig.controllers.is_empty() {
                return Err("The rig has no controllers yet (Build Skeleton)".into());
            }
            let preset = presets::capture(&e.scene, &rig, kind)?;
            // A name typed without an extension gets the presets' own.
            let path = if path.extension().is_none() {
                path.with_extension(presets::EXTENSION)
            } else {
                path.to_path_buf()
            };
            presets::save(&preset, &path)?;
        }
        "operandi.acs.presetLoad" => {
            let preset = read_any(&e.scene, &rig, path)?;
            if preset.template != rig.preset {
                return Err(format!(
                    "This preset is for a {} rig, not {}",
                    preset.template, rig.preset
                ));
            }
            let label = format!("Load {} Preset", preset.kind.label());
            match preset.kind {
                Kind::Guide => setup_step(e, root, &label, |e| {
                    Ok(presets::apply_guide(&mut e.scene, &rig, &preset)? > 0)
                })?,
                Kind::Pose => {
                    let auto = || presets::lands_opposite(&preset, &rig, e.scene.selection.item);
                    let mirror = match a.get("mirror") {
                        None | Some(Value::Null) => auto(),
                        Some(Value::Bool(b)) => *b,
                        Some(Value::String(s)) => match s.trim() {
                            "auto" => auto(),
                            "true" | "on" | "yes" => true,
                            "false" | "off" | "no" => false,
                            other => {
                                return Err(format!("mirror is auto, true or false, not {other}"));
                            }
                        },
                        Some(_) => return Err("mirror is auto, true or false".into()),
                    };
                    let values = if mirror {
                        presets::mirror_pose(&e.scene, &rig, &preset.values)?
                    } else {
                        preset.values.clone()
                    };
                    e.anim_step(&label, |e| {
                        Ok(presets::apply_pose(&mut e.scene, &rig, &values)? > 0)
                    })?
                }
                Kind::Rig => setup_step(e, root, &label, |e| {
                    Ok(presets::apply_rig(&mut e.scene, &rig, &preset)? > 0)
                })?,
                Kind::Action => e.anim_step(&label, |e| {
                    Ok(presets::apply_action(&mut e.scene, &rig, &preset)? > 0)
                })?,
            }
        }
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}

/// Reads one of our presets, or an ACS3 pose or action preset (`.lxp`,
/// lane 3d) turned into one for `rig`.
fn read_any(
    scene: &crate::Scene,
    rig: &crate::character_rig::CharacterRig,
    path: &Path,
) -> Result<presets::RigPreset> {
    let lxp = path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(acs3_lxp_presets::EXTENSION));
    if !lxp {
        return presets::read(path);
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let loaded = acs3_lxp_presets::load(scene, rig, &bytes)?;
    if loaded.preset.values.is_empty() && loaded.preset.curves.is_empty() {
        return Err(format!(
            "None of this ACS3 preset's {} channels match this rig's controllers",
            loaded.skipped.len()
        ));
    }
    Ok(loaded.preset)
}
