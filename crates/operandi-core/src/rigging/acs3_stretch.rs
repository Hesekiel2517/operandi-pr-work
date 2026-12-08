//! Auto Rig stretch controllers, ACS3 port phase 2 step 5: the cylinder
//! controllers that squash and stretch a part of the ACS3 Biped by their
//! scale (`Leg_Stretch`, `Arm_Stretch`, `Neck_Stretch`, `Head_Stretch`,
//! `Root_Stretch`, `Spine_HipsStretch`, `Spine_ChestStretch`).
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From the Biped preset (`Presets/Rigs/Biped.lxp`):
//!
//! - Names, shapes (`isShape cylinder`) and sizes (`isRadius`, `isSize.Z`,
//!   halved for the preset's reference size 2) of the `*Stretch (Ctrl)`
//!   items.
//! - A limb's Stretch controller sits in its own space that turns with
//!   the thigh or upper arm (`StretchCtrlSpace` takes the thigh output's
//!   world rotation). Its Z scale lengthens the bones (`scl.Z` times the
//!   rest length, `StretchedThighLength`, moves the next controllers along
//!   the bone); its X and Y scale squash the bones' thickness (`scl.X/Y`
//!   to the thigh and shin outputs' scale).
//! - Root_Stretch scales the whole rig; the spine's Hips and Chest
//!   Stretch, the Head's and the Neck's scale their part.
//!
//! How it is built here: links and expressions (acs3_links.rs) from the
//! controller's scale to the next controllers' positions (length) and to
//! the scale offset of the joints' Transform constraints (thickness), so
//! the joints and the skin squash while controllers keep their size.
//!
//! PROVISIONAL (ACSF-Q12 in docs/SPECIFICATION_QUESTIONS.md): a limb's Z
//! scale lengthens both of its bones (ACS3's leg wiring lengthens the
//! thigh); the stretch controllers hang from the controller of the part
//! they stretch (Root_Stretch follows the Root by Position and Rotation
//! constraints).
//!
//! Leftovers batch 1 adds `Shoulder_Stretch`, `Arm_HandStretch`, each
//! finger's `Stretch`, `Jaw_Stretch` and `Eyeball_Stretch`: the shoulder
//! and fingers work like the neck (Z lengthens the chain, X and Y squash
//! it), the hand, jaw and eyeballs like the head (their joint takes the
//! whole scale). PROVISIONAL (ACSF-Q50): their sizes are ours (the
//! preset's radii are drawn at a scale this port doesn't copy).
use crate::Result;
use crate::acs3_controllers::{Look, Shape, set_world};
use crate::character_rig::{CharacterRig, Part, Side, add_locator};
use crate::locator::LocatorKind;
use crate::rig::Piece;
use crate::rigging::acs3_links::{self as links, number};
use crate::scene::Scene;
use glam::{DMat4, DVec3};

/// The wiring module name (acs3_links tags).
const MODULE: &str = "stretch";

const fn cylinder(r: f64, h: f64) -> Look {
    Look {
        shape: Shape::Cylinder,
        size: DVec3::new(r, r, h),
        offset: DVec3::ZERO,
    }
}

/// Whether `role` is one of the stretch controllers.
pub fn is_role(role: &str) -> bool {
    let piece = role.rsplit('.').next().unwrap_or("");
    matches!(
        piece,
        "stretch" | "hipsStretch" | "chestStretch" | "handStretch"
    )
}

/// How a stretch controller is drawn: ACS3's cylinder sizes, halved.
pub fn look(role: &str) -> Option<Look> {
    let module = role.split('.').next().unwrap_or("");
    let piece = role.rsplit('.').next().unwrap_or("");
    Some(match (module, piece) {
        ("leg", "stretch") => cylinder(0.045, 0.025),
        ("arm", "stretch") => cylinder(0.036, 0.025),
        ("neck", "stretch") | ("head", "stretch") => cylinder(0.03, 0.02),
        ("root", "stretch") => cylinder(0.045, 0.02),
        ("spine", "hipsStretch") => cylinder(0.077, 0.05),
        ("spine", "chestStretch") => cylinder(0.082, 0.05),
        ("shoulder", "stretch") => cylinder(0.03, 0.02),
        ("arm", "handStretch") => cylinder(0.025, 0.015),
        ("jaw", "stretch") => cylinder(0.02, 0.012),
        ("eyeball", "stretch") => cylinder(0.016, 0.008),
        ("thumb", "stretch") => cylinder(0.01, 0.006),
        (f, "stretch") if crate::rigging::acs3_panels::FINGERS.contains(&f) => {
            cylinder(0.008, 0.006)
        }
        _ => return None,
    })
}

fn role(module: &str, side: Side, piece: &str) -> String {
    format!("{module}.{}.{piece}", side.token())
}

fn name(module: &str, side: Side, piece: &str) -> String {
    let side = match side {
        Side::Left => "Left.",
        Side::Right => "Right.",
        Side::Centre => "",
    };
    let p = match piece {
        "hipsStretch" => "HipsStretch",
        "chestStretch" => "ChestStretch",
        "handStretch" => "HandStretch",
        _ => "Stretch",
    };
    let m = match module {
        "spine" => "Spine".to_string(),
        other => {
            let mut t = other.to_string();
            if let Some(f) = t.get_mut(0..1) {
                f.make_ascii_uppercase();
            }
            t
        }
    };
    format!("{side}{m}_{p} (Ctrl)")
}

/// Makes or moves the item for stretch controller `role`.
fn place(
    scene: &mut Scene,
    rig: &CharacterRig,
    role: &str,
    name: &str,
    parent: Option<u64>,
    m: DMat4,
) -> Result<u64> {
    let id = match rig.controller(role).filter(|id| scene.item(*id).is_some()) {
        Some(id) => {
            if scene.item(id).and_then(|i| i.parent) != parent {
                scene.set_parent(id, parent, true)?;
            }
            id
        }
        None => add_locator(
            scene,
            LocatorKind::Controller,
            name,
            parent,
            m.w_axis.truncate(),
        )?,
    };
    set_world(scene, id, m)?;
    if let Some(item) = scene.item_mut(id)
        && item.name != name
    {
        item.name = name.to_string();
    }
    Ok(id)
}

/// The Transform constraint joint `joint` follows its controller by.
fn follow_piece(scene: &Scene, joint: u64) -> Option<u64> {
    scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| p.item == joint && p.kind == "transform")
        .map(|p| p.id)
}

/// `to`'s position follows `stretch`'s Z scale times its rest offset.
fn lengthen(scene: &mut Scene, tag: &str, stretch: u64, to: u64) -> Result<()> {
    let rest = scene
        .item(to)
        .map_or(DVec3::ZERO, |i| i.transform.translation);
    for (axis, v) in ["X", "Y", "Z"].iter().zip(rest.to_array()) {
        if v.abs() > 1e-12 {
            links::expression(
                scene,
                tag,
                &[("s", stretch, "scl.Z")],
                &format!("s * {}", number(v)),
                (to, &format!("pos.{axis}")),
            )?;
        }
    }
    Ok(())
}

/// Joint `joint`'s thickness (and, with `z`, its length) follows the
/// stretch controller's scale.
fn squash(scene: &mut Scene, tag: &str, stretch: u64, joint: u64, z: bool) -> Result<()> {
    let Some(piece) = follow_piece(scene, joint) else {
        return Ok(());
    };
    let axes: &[&str] = if z { &["X", "Y", "Z"] } else { &["X", "Y"] };
    for a in axes {
        links::link(
            scene,
            tag,
            (stretch, &format!("scl.{a}")),
            (piece, &format!("offset.scl.{a}")),
        )?;
    }
    Ok(())
}

/// Makes (or, rebuilding, moves) the stretch controllers of an ACS3 rig
/// whose controllers are built, and wires them again. Keeps ids and keys.
pub fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let tag = links::tag(MODULE, root);
    links::clear(scene, &tag);
    let Some(main) = rig.controller("root.C.main") else {
        return Ok(());
    };
    let world = |s: &Scene, id: u64| s.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    let at = |s: &Scene, id: u64| world(s, id).w_axis.truncate();
    let turned_like = |s: &Scene, id: u64, p: DVec3| {
        let (_, q, _) = world(s, id).to_scale_rotation_translation();
        DMat4::from_rotation_translation(q, p)
    };
    let mut made: Vec<Part> = Vec::new();
    let c = Side::Centre;

    // ---- limbs: the space turns with the thigh or upper arm.
    for side in [Side::Left, Side::Right] {
        for (module, chain) in [
            ("leg", ["thigh", "shin", "foot"]),
            ("arm", ["arm", "forearm", "hand"]),
        ] {
            let j = |p: &str| rig.joint(&role(module, side, p));
            let k = |p: &str| rig.controller(&role(module, side, p));
            let (Some(ja), Some(jb), Some(_), Some(ca), Some(cb), Some(cc)) = (
                j(chain[0]),
                j(chain[1]),
                j(chain[2]),
                k(chain[0]),
                k(chain[1]),
                k(chain[2]),
            ) else {
                continue;
            };
            let mid = (at(scene, ja) + at(scene, jb)) / 2.;
            let r = role(module, side, "stretch");
            let m = turned_like(scene, ca, mid);
            let id = place(scene, &rig, &r, &name(module, side, "stretch"), Some(ca), m)?;
            made.push(Part { role: r, item: id });
            lengthen(scene, &tag, id, cb)?;
            lengthen(scene, &tag, id, cc)?;
            squash(scene, &tag, id, ja, false)?;
            squash(scene, &tag, id, jb, false)?;
        }
    }

    // ---- the neck: its segments lengthen, the head moves out.
    let segs: Vec<u64> = (1..)
        .map_while(|i| rig.controller(&role("neck", c, &format!("seg{i}"))))
        .collect();
    let seg_joints: Vec<u64> = (1..)
        .map_while(|i| rig.joint(&role("neck", c, &format!("seg{i}"))))
        .collect();
    let head_c = rig.controller(&role("head", c, "base"));
    let head_j = rig.joint(&role("head", c, "base"));
    if let (Some(&first), Some(&first_j), Some(hc), Some(hj)) =
        (segs.first(), seg_joints.first(), head_c, head_j)
    {
        let next = seg_joints.get(1).copied().unwrap_or(hj);
        let mid = (at(scene, first_j) + at(scene, next)) / 2.;
        let r = role("neck", c, "stretch");
        let m = turned_like(scene, first, mid);
        let id = place(scene, &rig, &r, &name("neck", c, "stretch"), Some(first), m)?;
        made.push(Part { role: r, item: id });
        for &s in segs.iter().skip(1).chain([hc].iter()) {
            lengthen(scene, &tag, id, s)?;
        }
        for &j in &seg_joints {
            squash(scene, &tag, id, j, false)?;
        }
    }

    // ---- the head: scales the head joint.
    if let (Some(hc), Some(hj)) = (head_c, head_j) {
        let tip = rig
            .joint(&role("head", c, "tip"))
            .map_or(at(scene, hj), |t| at(scene, t));
        let mid = (at(scene, hj) + tip) / 2.;
        let r = role("head", c, "stretch");
        let m = turned_like(scene, hc, mid);
        let id = place(scene, &rig, &r, &name("head", c, "stretch"), Some(hc), m)?;
        made.push(Part { role: r, item: id });
        squash(scene, &tag, id, hj, true)?;
    }

    // ---- the spine's hips and chest: scale their joints.
    for (piece, ctrl_role, joint_role) in [
        ("hipsStretch", "spine.C.root", "spine.C.root"),
        ("chestStretch", "spine.C.chest", "spine.C.chest"),
    ] {
        let (Some(ctrl), Some(joint)) = (rig.controller(ctrl_role), rig.joint(joint_role)) else {
            continue;
        };
        let r = role("spine", c, piece);
        let m = turned_like(scene, ctrl, at(scene, joint));
        let id = place(scene, &rig, &r, &name("spine", c, piece), Some(ctrl), m)?;
        made.push(Part { role: r, item: id });
        squash(scene, &tag, id, joint, true)?;
    }

    extras(scene, &rig, &tag, &mut made)?;

    // ---- the root: scales the whole rig. It follows the Root controller
    // without taking its scale (it drives it).
    let r = role("root", c, "stretch");
    let m = turned_like(scene, main, at(scene, main));
    let group = rig.controllers_group;
    let id = place(scene, &rig, &r, &name("root", c, "stretch"), group, m)?;
    made.push(Part { role: r, item: id });
    for kind in ["position", "rotation"] {
        let pid = links::new_id(scene)?;
        let mut p = Piece::new(pid, kind, id, vec![main]);
        p.names.insert("acs3".into(), tag.clone());
        scene.animation.rig.pieces.push(p);
    }
    for a in ["X", "Y", "Z"] {
        let ch = format!("scl.{a}");
        links::link(scene, &tag, (id, &ch), (main, &ch))?;
    }

    let c = scene.character_rig_mut(root).expect("checked");
    c.controllers.retain(|p| !is_role(&p.role));
    c.controllers.extend(made);
    Ok(())
}

/// A chain's stretch controller (shoulder, fingers): it sits mid first
/// bone turned like the first controller; Z lengthens the chain (the
/// next controllers move out) and X and Y squash its joints.
fn chain_stretch(
    scene: &mut Scene,
    rig: &CharacterRig,
    tag: &str,
    (module, side): (&str, Side),
    ctrls: &[u64],
    joints: &[u64],
    next: &[u64],
) -> Result<Option<Part>> {
    let world = |s: &Scene, id: u64| s.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    let (Some(&first), Some(&first_j)) = (ctrls.first(), joints.first()) else {
        return Ok(None);
    };
    let Some(&tip) = joints.get(1) else {
        return Ok(None);
    };
    let mid = (world(scene, first_j).w_axis + world(scene, tip).w_axis).truncate() / 2.;
    let (_, q, _) = world(scene, first).to_scale_rotation_translation();
    let r = role(module, side, "stretch");
    let id = place(
        scene,
        rig,
        &r,
        &name(module, side, "stretch"),
        Some(first),
        DMat4::from_rotation_translation(q, mid),
    )?;
    for &c in ctrls.iter().skip(1).chain(next) {
        lengthen(scene, tag, id, c)?;
    }
    // The last joint is the chain's tip.
    for &j in &joints[..joints.len() - 1] {
        squash(scene, tag, id, j, false)?;
    }
    Ok(Some(Part { role: r, item: id }))
}

/// A part's stretch controller (hand, jaw, eyeballs): it sits on the
/// joint, turned like its controller, and the joint takes its whole scale.
fn part_stretch(
    scene: &mut Scene,
    rig: &CharacterRig,
    tag: &str,
    (module, side, piece): (&str, Side, &str),
    ctrl: u64,
    joint: u64,
) -> Result<Part> {
    let world = |s: &Scene, id: u64| s.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    let (_, q, _) = world(scene, ctrl).to_scale_rotation_translation();
    let at = world(scene, joint).w_axis.truncate();
    let r = role(module, side, piece);
    let id = place(
        scene,
        rig,
        &r,
        &name(module, side, piece),
        Some(ctrl),
        DMat4::from_rotation_translation(q, at),
    )?;
    squash(scene, tag, id, joint, true)?;
    Ok(Part { role: r, item: id })
}

/// The shoulder, hand, finger, jaw and eyeball stretch controllers
/// (leftovers batch 1).
fn extras(scene: &mut Scene, rig: &CharacterRig, tag: &str, made: &mut Vec<Part>) -> Result<()> {
    let c = Side::Centre;
    for side in [Side::Left, Side::Right] {
        let k = |m: &str, p: &str| rig.controller(&role(m, side, p));
        let j = |m: &str, p: &str| rig.joint(&role(m, side, p));
        // Shoulder: lengthens towards the arm.
        if let (Some(sc), Some(sj), Some(st), Some(ac)) = (
            k("shoulder", "base"),
            j("shoulder", "base"),
            j("shoulder", "tip"),
            k("arm", "arm"),
        ) {
            made.extend(chain_stretch(
                scene,
                rig,
                tag,
                ("shoulder", side),
                &[sc],
                &[sj, st],
                &[ac],
            )?);
        }
        if let (Some(hc), Some(hj)) = (k("arm", "hand"), j("arm", "hand")) {
            made.push(part_stretch(
                scene,
                rig,
                tag,
                ("arm", side, "handStretch"),
                hc,
                hj,
            )?);
        }
        for f in crate::rigging::acs3_panels::FINGERS {
            let ctrls: Vec<u64> = (1..).map_while(|i| k(f, &format!("seg{i}"))).collect();
            let mut joints: Vec<u64> = (1..).map_while(|i| j(f, &format!("seg{i}"))).collect();
            if let Some(t) = j(f, "tip") {
                joints.push(t);
            }
            made.extend(chain_stretch(
                scene,
                rig,
                tag,
                (f, side),
                &ctrls,
                &joints,
                &[],
            )?);
        }
        if let (Some(ec), Some(ej)) = (k("eyeball", "main"), j("eyeball", "main")) {
            made.push(part_stretch(
                scene,
                rig,
                tag,
                ("eyeball", side, "stretch"),
                ec,
                ej,
            )?);
        }
    }
    if let (Some(jc), Some(jj)) = (
        rig.controller(&role("jaw", c, "main")),
        rig.joint(&role("jaw", c, "main")),
    ) {
        made.push(part_stretch(
            scene,
            rig,
            tag,
            ("jaw", c, "stretch"),
            jc,
            jj,
        )?);
    }
    Ok(())
}
