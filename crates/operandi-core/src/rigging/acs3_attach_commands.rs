//! The Auto Rig's attachment and resolution commands (ACS3 port,
//! acs3_attach.rs): ACS-00, each a named command the MCP bridge reaches,
//! one undo step (UIC-224). Attaching runs in the Form context (Setup
//! mode), so the rest offset is taken from the rest pose.
//!
//! Ported from Auto Character System 3 by Lukasz Pazera, MIT; see
//! acs3_attach.rs for the sources.
use crate::character_rig::CharacterRig;
use crate::character_rig_commands::{NO_RIG, ids, target_rig, text};
use crate::rigging::acs3_attach::{self as attach, AttachKind};
use crate::rigging::acs3_bind_commands::{form_step, meshes_arg};
use crate::rigging::acs3_merge as merge;
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// `joint` (an id or a role such as `head.C.base`), else the last picked
/// joint of the rig.
fn joint_arg(scene: &Scene, rig: &CharacterRig, a: &Args) -> Result<u64> {
    match a.get("joint") {
        Some(Value::String(s)) if s.contains('.') => rig
            .joint(s)
            .ok_or_else(|| format!("No joint {s} in this rig")),
        Some(Value::Null) | None => scene
            .picked_items()
            .into_iter()
            .rev()
            .find(|&i| rig.joints.iter().any(|p| p.item == i))
            .ok_or_else(|| "Select the items, then the rig joint to attach them to".into()),
        Some(_) => {
            crate::character_rig_commands::id_arg(a, "joint")?.ok_or_else(|| "Give joint".into())
        }
    }
}

/// `items`, else the picked items that aren't the rig's own.
fn items_arg(scene: &Scene, rig: &CharacterRig, a: &Args) -> Result<Vec<u64>> {
    let items = ids(a, "items")?.unwrap_or_else(|| {
        scene
            .picked_items()
            .into_iter()
            .filter(|&i| !rig.owns(i))
            .collect()
    });
    if items.is_empty() {
        return Err("Select the items".into());
    }
    Ok(items)
}

fn name_arg<'a>(a: &'a Args, default: &'a str) -> &'a str {
    text(a, "name").unwrap_or(default)
}

/// The handler for the attachment and resolution commands.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let root = target_rig(&e.scene, a)?;
    let rig = e.scene.character_rig(root).ok_or(NO_RIG)?.clone();
    match name {
        "operandi.acs.rigidAttach" => {
            let joint = joint_arg(&e.scene, &rig, a)?;
            let items = items_arg(&e.scene, &rig, a)?;
            form_step(e, root, "Attach Rigid Meshes", |e| {
                attach::attach(&mut e.scene, root, &items, joint, AttachKind::Rigid)?;
                Ok(true)
            })?;
        }
        "operandi.acs.detach" => {
            let items = items_arg(&e.scene, &rig, a)?;
            form_step(e, root, "Detach from Rig", |e| {
                attach::detach(&mut e.scene, root, &items)?;
                Ok(true)
            })?;
        }
        "operandi.acs.proxyAutoSetup" => {
            let label = name_arg(a, attach::PROXY_RESOLUTION).to_owned();
            form_step(e, root, "Bind Proxies", |e| {
                attach::proxy_setup(&mut e.scene, root, &label)?;
                Ok(true)
            })?;
        }
        "operandi.acs.boxProxyAutoSetup" => {
            let label = name_arg(a, attach::BOX_PROXY_RESOLUTION).to_owned();
            form_step(e, root, "Box Proxies", |e| {
                attach::box_proxy_setup(&mut e.scene, root, &label)?;
                Ok(true)
            })?;
        }
        "operandi.acs.mergeRigid" => run_merge(e, root, a)?,
        _ => run_resolution(e, root, name, a)?,
    }
    Ok(None)
}

/// `operandi.acs.mergeRigid`: the given (else the selected, else every)
/// rigid mesh merged into `into` (else the shown resolution's first bound
/// bind mesh).
fn run_merge(e: &mut Editor, root: u64, a: &Args) -> Result<()> {
    let all = merge::rigid_meshes(&e.scene, root);
    let rigid = match ids(a, "items")? {
        Some(items) => items,
        None => {
            let picked: Vec<u64> = e
                .scene
                .picked_items()
                .into_iter()
                .filter(|i| all.contains(i))
                .collect();
            if picked.is_empty() { all } else { picked }
        }
    };
    let into = match crate::character_rig_commands::id_arg(a, "into")? {
        Some(m) => m,
        None => merge::default_target(&e.scene, root)
            .ok_or("Bind a mesh to the rig first: rigid meshes merge into a bound mesh")?,
    };
    form_step(e, root, "Merge Rigid Meshes", |e| {
        merge::merge_rigid(&mut e.scene, root, &rigid, into)?;
        Ok(true)
    })
}

/// The resolution commands (ACS3 `rs.bind.*Resolution*`).
fn run_resolution(e: &mut Editor, root: u64, name: &str, a: &Args) -> Result<()> {
    let label = text(a, "name").map(str::to_owned);
    let need = || {
        label
            .clone()
            .ok_or_else(|| "Give name (a resolution)".to_string())
    };
    match name {
        "operandi.acs.resolutionAdd" => {
            let label = need()?;
            let meshes = match ids(a, "items")? {
                Some(_) => meshes_arg(&e.scene, a, "")?,
                None => crate::rigging::acs3_bind_commands::picked_meshes(&e.scene),
            };
            e.anim_step("Add Resolution", |e| {
                attach::add_resolution(&mut e.scene, root, &label, &meshes)?;
                Ok(true)
            })
        }
        "operandi.acs.resolutionRemove" => {
            let label = need()?;
            e.anim_step("Remove Resolution", |e| {
                attach::remove_resolution(&mut e.scene, root, &label)?;
                Ok(true)
            })
        }
        "operandi.acs.resolutionRename" => {
            let (label, to) = (
                need()?,
                text(a, "newName").ok_or("Give newName")?.to_owned(),
            );
            e.anim_step("Rename Resolution", |e| {
                attach::rename_resolution(&mut e.scene, root, &label, &to)?;
                Ok(true)
            })
        }
        "operandi.acs.resolutionSet" => {
            // An empty or missing name shows every mesh.
            let label = label.filter(|l| !l.trim().is_empty());
            e.anim_step("Switch Resolution", |e| {
                attach::set_resolution(&mut e.scene, root, label.as_deref())?;
                Ok(true)
            })
        }
        "operandi.acs.resolutionAssign" | "operandi.acs.resolutionUnassign" => {
            let label = need()?;
            let meshes = meshes_arg(&e.scene, a, "Select the meshes")?;
            let add = name == "operandi.acs.resolutionAssign";
            let step = if add {
                "Add to Resolution"
            } else {
                "Take out of Resolution"
            };
            e.anim_step(step, |e| {
                attach::assign_resolution(&mut e.scene, root, &label, &meshes, add)?;
                Ok(true)
            })
        }
        _ => Err(format!("Unknown Auto Rig command {name}")),
    }
}

/// What the Rig tab's Resolution field shows (ACS3's
/// `rs.bind.resolutionPopup`): the rig's resolutions, and which is shown
/// (`None`: every mesh shows).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolutionChoice {
    pub rig: u64,
    pub names: Vec<String>,
    pub current: Option<usize>,
}

/// The Resolution field's choice: the selected (else newest) rig's
/// resolutions, if it has any.
pub fn selected_resolutions(scene: &Scene) -> Option<ResolutionChoice> {
    let root = target_rig(scene, &Args::new()).ok()?;
    let rig = scene.character_rig(root)?;
    if rig.resolutions.is_empty() {
        return None;
    }
    let names: Vec<String> = rig.resolutions.iter().map(|r| r.name.clone()).collect();
    let current = attach::current(rig).and_then(|r| names.iter().position(|n| *n == r.name));
    Some(ResolutionChoice {
        rig: root,
        names,
        current,
    })
}
