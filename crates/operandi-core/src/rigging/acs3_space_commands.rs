//! The Auto Rig's space switching commands (ACS3 port phase 2 step 6,
//! acs3_spaces.rs), each one undo step (UIC-224) the MCP bridge reaches
//! (ACS-00). ACS3 names: `rs.controller.animSpace`,
//! `rs.ctrl.setDynaParent`, `rs.ctrl.addParent`, `rs.ctrl.removeParent`,
//! `rs.controller.changeDefaultDynaSpace`, `rs.controller.animSpaceEnv`
//! (Auto Character System 3 by Lukasz Pazera, MIT; see acs3_spaces.rs).
use crate::character_rig_commands::{NO_RIG, flag, setup_step, target_rig, text};
use crate::rigging::acs3_spaces as spaces;
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The handler for `operandi.acs.animSpace` and `operandi.acs.space*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let root = target_rig(&e.scene, a)?;
    let ctrl = controller(&e.scene, root, a)?;
    let t = e.anim.key_time.unwrap_or(e.scene.time.current);
    match name {
        "operandi.acs.animSpace" => {
            let dynamic = match text(a, "space").map(str::trim) {
                Some("dynamic") => true,
                Some("fixed") => false,
                Some("toggle") | None => spaces::switcher(&e.scene, ctrl).is_none(),
                Some(other) => {
                    return Err(format!("space is fixed, dynamic or toggle, not {other}"));
                }
            };
            let label = if dynamic {
                "Dynamic Space"
            } else {
                "Fixed Space"
            };
            // ACS3 edits animation spaces in Setup (the rig's setup state).
            setup_step(e, root, label, |e| {
                let had = spaces::switcher(&e.scene, ctrl).is_some();
                if dynamic {
                    spaces::make_dynamic(&mut e.scene, root, ctrl)?;
                } else {
                    spaces::make_fixed(&mut e.scene, ctrl)?;
                }
                Ok(had != dynamic)
            })?;
        }
        "operandi.acs.spaceSet" => {
            let index = space_index(&e.scene, ctrl, a)?;
            e.anim_step("Switch Space", |e| {
                spaces::switch(&mut e.scene, ctrl, index, t)?;
                Ok(true)
            })?;
        }
        "operandi.acs.spaceAdd" => {
            let parent = parent_arg(e, ctrl, a)?;
            e.anim_step("Add Space", |e| {
                spaces::add_parent(&mut e.scene, ctrl, parent, t)?;
                Ok(true)
            })?;
        }
        "operandi.acs.spaceRemove" => {
            e.anim_step("Remove Space", |e| {
                spaces::remove_current(&mut e.scene, ctrl, t)?;
                Ok(true)
            })?;
        }
        "operandi.acs.spaceDefault" => {
            let parent = parent_arg(e, ctrl, a)?;
            setup_step(e, root, "Change Default Space", |e| {
                spaces::set_default(&mut e.scene, root, ctrl, parent)?;
                Ok(true)
            })?;
        }
        "operandi.acs.spaceAnimated" => {
            let piece = spaces::switcher(&e.scene, ctrl)
                .map(|p| p.id)
                .ok_or("That controller's space is Fixed; make it Dynamic first")?;
            let now = spaces::is_animated(&e.scene, piece);
            let on = match text(a, "on").map(str::trim) {
                Some("toggle") => !now,
                _ => flag(a, "on")?.unwrap_or(!now),
            };
            let label = if on {
                "Animate Space"
            } else {
                "Unanimate Space"
            };
            e.anim_step(label, |e| {
                spaces::set_animated(&mut e.scene, ctrl, on)?;
                Ok(on != now)
            })?;
        }
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}

/// What the rig tab's Space field offers (ACS3's Space Switching Tools
/// popover, `rs.ctrl.setDynaParent ?`): the selected Dynamic controller,
/// its spaces' names (World, Default, then the added parents) and the one
/// it follows now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceChoice {
    pub controller: u64,
    pub spaces: Vec<String>,
    pub current: usize,
}

/// The Space field's choice for the selection: the first selected
/// controller of the selected (else newest) rig, if its space is Dynamic.
pub fn selected_spaces(scene: &Scene) -> Option<SpaceChoice> {
    let none = Args::new();
    let root = target_rig(scene, &none).ok()?;
    let ctrl = controller(scene, root, &none).ok()?;
    let rig = scene.character_rig(root)?;
    let entry = spaces::query(scene, rig)
        .into_iter()
        .find(|v| v["controller"].as_u64() == Some(ctrl))?;
    let names = entry["spaces"]
        .as_array()?
        .iter()
        .map(|s| s["name"].as_str().unwrap_or("?").to_owned())
        .collect();
    Some(SpaceChoice {
        controller: ctrl,
        spaces: names,
        current: entry["space"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())?,
    })
}

/// The controller `controller` names (an id or a role, `arm.L.ikHand`),
/// else the first selected controller of the rig (ACS3 works on the
/// selection).
fn controller(scene: &Scene, root: u64, a: &Args) -> Result<u64> {
    if a.contains_key("controller") {
        return crate::character_rig_commands::controller_arg(scene, root, a);
    }
    let rig = scene.character_rig(root).ok_or(NO_RIG)?;
    scene
        .picked_items()
        .into_iter()
        .find(|i| rig.controllers.iter().any(|p| p.item == *i))
        .ok_or_else(|| "Select a controller of the rig, or give controller".into())
}

/// `space`: world, default, a space number (0 World, 1 Default, 2 ...),
/// or an added parent's id or name.
fn space_index(scene: &Scene, ctrl: u64, a: &Args) -> Result<usize> {
    let p = spaces::switcher(scene, ctrl)
        .ok_or("That controller's space is Fixed; make it Dynamic first")?;
    let given = match a.get("space") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.trim().to_owned(),
        _ => return Err("Give space (world, default, a number or a parent's name)".into()),
    };
    match given.to_ascii_lowercase().as_str() {
        "world" => return Ok(spaces::WORLD),
        "default" => return Ok(spaces::DEFAULT),
        _ => {}
    }
    if let Ok(n) = given.parse::<usize>() {
        return Ok(n);
    }
    p.targets
        .iter()
        .position(|&t| scene.item(t).is_some_and(|i| i.name == given))
        .map(|i| i + 1)
        .ok_or_else(|| format!("No space {given}"))
}

/// `parent`: an item id, an item name, or a controller role; else the
/// item picked after the controller (ACS3: the controller, then its new
/// parent).
fn parent_arg(e: &Editor, ctrl: u64, a: &Args) -> Result<u64> {
    let scene = &e.scene;
    let given = match a.get("parent") {
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::String(s)) => Some(s.trim().to_owned()),
        _ => None,
    };
    let Some(given) = given else {
        let picked = scene.picked_items();
        return picked
            .iter()
            .position(|&i| i == ctrl)
            .and_then(|at| picked.get(at + 1).copied())
            .ok_or_else(|| "Select the controller, then the item it should follow".into());
    };
    if let Ok(id) = given.parse::<u64>() {
        return scene
            .item(id)
            .map(|_| id)
            .ok_or_else(|| format!("No item {id}"));
    }
    if let Some(id) = scene
        .character_rig_of(ctrl)
        .and_then(|r| r.controller(&given))
    {
        return Ok(id);
    }
    scene
        .items
        .iter()
        .find(|i| i.name == given)
        .map(|i| i.id)
        .ok_or_else(|| format!("No item named {given}"))
}
