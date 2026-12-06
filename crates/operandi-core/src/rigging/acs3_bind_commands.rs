//! The Auto Rig's bind commands (ACS3 port, acs3_bind.rs): ACS-00, every
//! one is a named command the MCP bridge reaches. Edits are one undo step
//! each (UIC-224). The bind edits run in the Form context (Setup mode,
//! ACS-02) as `operandi.acs.bind` always has; the context stays Form
//! afterwards and goes back to what it was if the edit fails.
//!
//! Ported from Auto Character System 3 by Lukasz Pazera, MIT; see
//! acs3_bind.rs for the sources.
use crate::character_rig::{CharacterRig, RigContext, Side};
use crate::character_rig_commands::{NO_RIG, flag, id_arg, ids, num, set_setup, target_rig, text};
use crate::generator_ops::TransferSampling;
use crate::rigging::acs3_bind as bind;
use crate::skin_commands::skin_op;
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

type Args = Map<String, Value>;

fn is_mesh(scene: &Scene, id: u64) -> bool {
    scene.item(id).is_some_and(|i| i.is_mesh())
}

/// The selected mesh items, in pick order.
pub(crate) fn picked_meshes(scene: &Scene) -> Vec<u64> {
    scene
        .picked_items()
        .into_iter()
        .filter(|&i| is_mesh(scene, i))
        .collect()
}

/// `items`, else the selected meshes; never empty.
pub(crate) fn meshes_arg(scene: &Scene, a: &Args, none: &str) -> Result<Vec<u64>> {
    let meshes = ids(a, "items")?.unwrap_or_else(|| picked_meshes(scene));
    if meshes.is_empty() {
        return Err(none.into());
    }
    for &m in &meshes {
        if !is_mesh(scene, m) {
            return Err(format!("{m} isn't a mesh item"));
        }
    }
    Ok(meshes)
}

/// `items`, else the selected meshes bound to the rig, else (`all`) every
/// mesh bound to it.
fn bound_meshes_arg(scene: &Scene, rig: &CharacterRig, a: &Args, all: bool) -> Result<Vec<u64>> {
    if ids(a, "items")?.is_some() {
        return meshes_arg(scene, a, "");
    }
    let mut meshes: Vec<u64> = picked_meshes(scene)
        .into_iter()
        .filter(|&m| bind::is_bound(scene, rig, m))
        .collect();
    if meshes.is_empty() && all {
        meshes = crate::character_rig::bound_meshes(scene, rig);
    }
    if meshes.is_empty() {
        return Err("Select meshes bound to the rig".into());
    }
    Ok(meshes)
}

/// Runs `edit` as one undo step in the rig's Form context (Setup mode).
/// The context stays Form; if the edit fails it goes back.
pub(crate) fn form_step(
    e: &mut Editor,
    root: u64,
    label: &str,
    edit: impl FnOnce(&mut Editor) -> Result<bool>,
) -> Result<()> {
    let was = e.scene.character_rig(root).map(|c| c.context);
    if let Some(c) = e.scene.character_rig_mut(root) {
        c.context = RigContext::Form;
    }
    set_setup(e, true);
    let result = e.anim_step(label, edit);
    if result.is_err()
        && let Some(w) = was
    {
        if let Some(c) = e.scene.character_rig_mut(root) {
            c.context = w;
        }
        set_setup(e, w.is_setup());
    }
    result
}

/// `map`: `role=map` (or `joint name=map`) pairs, comma separated.
fn map_arg(a: &Args) -> Result<BTreeMap<String, String>> {
    let Some(s) = text(a, "map") else {
        return Ok(BTreeMap::new());
    };
    s.split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let (k, v) = p
                .split_once('=')
                .ok_or_else(|| format!("map is role=map pairs, not {p}"))?;
            Ok((k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

/// `from` (a bound mesh), else the selected mesh bound to the rig; and the
/// targets: `items`, else the other selected meshes (ACS3 `rs.bind.copy`).
fn copy_pair(scene: &Scene, rig: &CharacterRig, a: &Args) -> Result<(u64, Vec<u64>)> {
    let picked = picked_meshes(scene);
    let from = match id_arg(a, "from")? {
        Some(f) => f,
        None => picked
            .iter()
            .copied()
            .find(|&m| bind::is_bound(scene, rig, m))
            .ok_or("Select a mesh bound to the rig, and the meshes to give its bind")?,
    };
    let to: Vec<u64> = match ids(a, "items")? {
        Some(t) => t,
        None => picked.into_iter().filter(|&m| m != from).collect(),
    };
    if to.is_empty() {
        return Err("Select the meshes to give the bind to as well".into());
    }
    Ok((from, to))
}

/// The handler for the bind commands.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let root = target_rig(&e.scene, a)?;
    let rig = e.scene.character_rig(root).ok_or(NO_RIG)?.clone();
    match name {
        "operandi.acs.bind" => run_bind(e, root, &rig, a)?,
        "operandi.acs.meshAssign" => {
            let meshes = meshes_arg(&e.scene, a, "Select the meshes to bind to the rig")?;
            e.anim_step("Assign Bind Meshes", |e| {
                bind::assign(&mut e.scene, root, &meshes)
            })?;
        }
        "operandi.acs.meshUnassign" => run_unassign(e, root, &rig, a)?,
        "operandi.acs.unbind" => {
            let meshes = bound_meshes_arg(&e.scene, &rig, a, false)?;
            let keep = flag(a, "keepMaps")?.unwrap_or(true);
            form_step(e, root, "Unbind", |e| {
                for &m in &meshes {
                    bind::unbind(&mut e.scene, &rig, m, keep)?;
                }
                Ok(true)
            })?;
        }
        "operandi.acs.bindFromMap" => {
            let meshes = meshes_arg(&e.scene, a, "Select the meshes to bind")?;
            let given = map_arg(a)?;
            form_step(e, root, "Bind from Maps", |e| {
                for &m in &meshes {
                    bind::bind_from_maps(&mut e.scene, &rig, m, &given)?;
                }
                bind::assign(&mut e.scene, root, &meshes)?;
                Ok(true)
            })?;
        }
        "operandi.acs.bindCopy" | "operandi.acs.bindTransfer" => run_copy(e, root, &rig, name, a)?,
        "operandi.acs.mirrorWeights" => run_mirror(e, root, &rig, a)?,
        "operandi.acs.optimize" => {
            let meshes = bound_meshes_arg(&e.scene, &rig, a, true)?;
            form_step(e, root, "Optimize Bind", |e| {
                let mut removed = 0;
                for &m in &meshes {
                    removed += bind::optimize(&mut e.scene, &rig, m)?;
                }
                Ok(removed > 0)
            })?;
        }
        "operandi.acs.selectDeforming" => {
            let mesh = match id_arg(a, "item")? {
                Some(m) => m,
                None => *picked_meshes(&e.scene)
                    .last()
                    .ok_or("Select a mesh bound to the rig")?,
            };
            let joints = bind::deforming_joints(&e.scene, &rig, mesh)?;
            e.anim_step("Select Deforming Joints", |e| {
                let (last, rest) = joints.split_last().ok_or("No joint moves this mesh")?;
                e.scene.select_item(Some(*last));
                e.scene.selection.also = rest.to_vec().into();
                Ok(true)
            })?;
        }
        _ => return Err(format!("Unknown bind command {name}")),
    }
    Ok(None)
}

/// `operandi.acs.bind` (ACS-41): binds meshes (`items`, else the selected
/// meshes, else the rig's bind meshes not yet bound) with Bind
/// (skin_bind.rs) from the rig's root joint, in the Form context. What it
/// binds joins the rig's bind meshes.
fn run_bind(e: &mut Editor, root: u64, rig: &CharacterRig, a: &Args) -> Result<()> {
    let joint = rig
        .root_joint()
        .filter(|j| e.scene.item(*j).is_some())
        .ok_or("Build the skeleton first (Rig tab ▸ Build Skeleton)")?;
    let mut meshes: Vec<u64> = match ids(a, "items")? {
        Some(m) => m,
        None => picked_meshes(&e.scene),
    };
    if meshes.is_empty() {
        meshes = rig
            .bind_meshes
            .iter()
            .copied()
            .filter(|&m| skin_op(&e.scene, m).is_err())
            .collect();
    }
    if meshes.is_empty() {
        return Err("Select the meshes to bind".into());
    }
    for &m in &meshes {
        if !is_mesh(&e.scene, m) {
            return Err(format!("{m} isn't a mesh item"));
        }
        if skin_op(&e.scene, m).is_ok() {
            return Err(format!(
                "{} is bound already; Unbind it first",
                e.scene.item(m).expect("checked").name
            ));
        }
    }
    let o = crate::skin_bind::options(a)?;
    let mut failure = None;
    let result = form_step(e, root, "Bind", |e| {
        crate::skin_bind::bind_all(&mut e.scene, &meshes, joint, &o, &mut failure)?;
        bind::assign(&mut e.scene, root, &meshes)?;
        Ok(true)
    });
    if result.is_err() {
        crate::skin_bind::select_failure(&mut e.scene, failure);
    }
    result
}

/// `operandi.acs.meshUnassign`: bound meshes are refused unless
/// `autoUnbind` (ACS3 asks; a script says so), which unbinds them first,
/// keeping their maps.
fn run_unassign(e: &mut Editor, root: u64, rig: &CharacterRig, a: &Args) -> Result<()> {
    let meshes = meshes_arg(&e.scene, a, "Select the bind meshes to take off the rig")?;
    let auto = flag(a, "autoUnbind")?.unwrap_or(false);
    e.anim_step("Unassign Bind Meshes", |e| {
        for &m in &meshes {
            if auto && bind::is_bound(&e.scene, rig, m) {
                bind::unbind(&mut e.scene, rig, m, true)?;
            }
        }
        bind::unassign(&mut e.scene, root, &meshes)?;
        Ok(true)
    })?;
    Ok(())
}

/// `operandi.acs.bindCopy` / `bindTransfer` (ACS3 `rs.bind.copy`,
/// `rs.bind.transfer`): the targets join the rig's bind meshes.
fn run_copy(e: &mut Editor, root: u64, rig: &CharacterRig, name: &str, a: &Args) -> Result<()> {
    let (from, to) = copy_pair(&e.scene, rig, a)?;
    let transfer = name == "operandi.acs.bindTransfer";
    let sampling = match text(a, "method").unwrap_or("distance") {
        "distance" => TransferSampling::Distance,
        "raycast" => TransferSampling::Raycast,
        other => return Err(format!("method is distance or raycast, not {other}")),
    };
    let label = if transfer {
        "Transfer Bind"
    } else {
        "Copy Bind"
    };
    form_step(e, root, label, |e| {
        for &m in &to {
            if transfer {
                bind::transfer_bind(&mut e.scene, rig, from, m, sampling)?;
            } else {
                bind::copy_bind(&mut e.scene, rig, from, m)?;
            }
        }
        bind::assign(&mut e.scene, root, &to)?;
        Ok(true)
    })
}

/// `operandi.acs.mirrorWeights` (ACS3 `rs.bind.mirrorWeights`): from the
/// right by default, as ACS3.
fn run_mirror(e: &mut Editor, root: u64, rig: &CharacterRig, a: &Args) -> Result<()> {
    let meshes = bound_meshes_arg(&e.scene, rig, a, false)?;
    let from = match text(a, "from").unwrap_or("right") {
        "right" | "R" => Side::Right,
        "left" | "L" => Side::Left,
        other => return Err(format!("from is right or left, not {other}")),
    };
    let only: Option<Vec<String>> = text(a, "joints").map(|s| {
        s.split(',')
            .map(|r| r.trim().to_owned())
            .filter(|r| !r.is_empty())
            .collect()
    });
    let tol = num(a, "tolerance")?.unwrap_or(bind::MIRROR_TOLERANCE);
    if !(tol.is_finite() && tol > 0.) {
        return Err("tolerance is a distance above 0".into());
    }
    // ACS3's symType: default (by place) or topology.
    let by = match text(a, "symmetry").unwrap_or("position") {
        "position" | "default" => bind::MirrorMatch::Position(tol),
        "topology" => bind::MirrorMatch::Topology,
        other => return Err(format!("symmetry is position or topology, not {other}")),
    };
    form_step(e, root, "Mirror Weights", |e| {
        for &m in &meshes {
            bind::mirror_weights(&mut e.scene, rig, m, from, only.as_deref(), by)?;
        }
        Ok(true)
    })
}

/// `operandi.acs.bindMap`: the bind map (ACS-42) of a mesh as JSON: each
/// joint of the rig with the weight map Bind from Maps would use.
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<String>> {
    if name != "operandi.acs.bindMap" {
        return None;
    }
    Some((|| {
        let root = target_rig(&e.scene, a)?;
        let rig = e.scene.character_rig(root).ok_or(NO_RIG)?;
        let mesh = match id_arg(a, "item")? {
            Some(m) => m,
            None => *picked_meshes(&e.scene).last().ok_or("Select a mesh")?,
        };
        let joints: Vec<Value> = bind::map_matches(&e.scene, rig, mesh, &map_arg(a)?)?
            .into_iter()
            .map(|m| {
                let joint_name = e.scene.item(m.joint).map(|i| i.name.clone());
                json!({ "role": m.role, "joint": m.joint, "name": joint_name, "map": m.map })
            })
            .collect();
        let bound = bind::is_bound(&e.scene, rig, mesh);
        Ok(json!({ "rig": root, "item": mesh, "bound": bound, "joints": joints }).to_string())
    })())
}

/// One joint's row in the Bind Map dialog: its role, name and the map
/// Bind from Maps would give it now.
#[derive(Debug, Clone, PartialEq)]
pub struct BindMapRow {
    pub role: String,
    pub name: String,
    pub map: Option<String>,
}

/// What the Bind Map dialog edits (ACS3's per-joint map popups,
/// `rs.bind.mapBindLocator`): an unbound mesh, its usable weight maps and
/// each joint's match.
#[derive(Debug, Clone, PartialEq)]
pub struct BindMapChoice {
    pub rig: u64,
    pub mesh: u64,
    pub maps: Vec<String>,
    pub joints: Vec<BindMapRow>,
}

/// The Bind Map dialog's choice for the selection: the last selected mesh
/// and the selected (else newest) rig; refused when the mesh is bound
/// already or has no weight maps.
pub fn bind_map_choice(scene: &Scene) -> Result<BindMapChoice> {
    let root = target_rig(scene, &Args::new())?;
    let rig = scene.character_rig(root).ok_or(NO_RIG)?;
    let mesh = *picked_meshes(scene).last().ok_or("Select a mesh")?;
    if skin_op(scene, mesh).is_ok() {
        return Err("The mesh is bound already; Unbind it first".into());
    }
    let maps = bind::usable_maps(scene, mesh);
    if maps.is_empty() {
        return Err("The mesh has no weight maps to bind with".into());
    }
    let joints = bind::map_matches(scene, rig, mesh, &BTreeMap::new())?
        .into_iter()
        .map(|m| BindMapRow {
            name: scene
                .item(m.joint)
                .map_or_else(|| m.role.clone(), |i| i.name.clone()),
            role: m.role,
            map: m.map,
        })
        .collect();
    Ok(BindMapChoice {
        rig: root,
        mesh,
        maps,
        joints,
    })
}
