//! Muscles for a whole rig (spec muscles stage 2, part C): Add Arm
//! Muscles (MU-40), Add Body Muscles (MU-80, MU-81) and Mirror Muscle
//! (MU-82). Operandi's own add-on to the rig (MU-03): it reads the bind
//! skeleton's joints and adds items beside them; nothing ported from
//! ACS3 changes.
use crate::character_rig::{self as cr, CharacterRig};
use crate::locator::LocatorKind;
use crate::muscle::{self, MUSCLE_OP, MuscleValues, PUSH_OP};
use crate::muscle_commands::{
    self as mc, MUSCLES_GROUP, add_muscle, attach, id_arg, ids, to_value, write_op,
};
use crate::{Command, Editor, Result, Scene};
use glam::{DMat4, DVec3};
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// A bone of the bind skeleton, by the roles of the joints at its two
/// ends; `{s}` is the side's letter.
type Bone = (&'static str, &'static str);
const UPPER_ARM: Bone = ("arm.{s}.arm", "arm.{s}.forearm");
const FOREARM: Bone = ("arm.{s}.forearm", "arm.{s}.hand");
const HAND: Bone = ("arm.{s}.hand", "arm.{s}.handTip");
const THIGH: Bone = ("leg.{s}.thigh", "leg.{s}.shin");
const SHIN: Bone = ("leg.{s}.shin", "leg.{s}.foot");
const FOOT: Bone = ("leg.{s}.foot", "leg.{s}.footToes");
/// From the chest joint out to the shoulder.
const CHEST: Bone = ("spine.C.chest", "shoulder.{s}.base");
/// The collarbone, from the chest out to the top of the arm.
const SHOULDER: Bone = ("shoulder.{s}.base", "shoulder.{s}.tip");
/// The bottom of the spine (the hips) and the middle of the back.
const HIPS: Bone = ("spine.C.root", "spine.C.vertebra1");
const BACK: Bone = ("spine.C.vertebra1", "spine.C.chest");
/// The top of the chest, up to the base of the neck.
const UPPER_CHEST: Bone = ("spine.C.chest", "spine.C.chestTip");
const NECK: Bone = ("neck.C.seg1", "head.C.base");
const HEAD: Bone = ("head.C.base", "head.C.tip");
const JAW: Bone = ("jaw.C.main", "jaw.C.tip");

/// Where one end of a muscle sits: a fraction `along` a bone from its
/// first joint (negative is back past that joint), then `front`, `up`
/// and `out` (away from the body's middle, towards the muscle's side) of
/// the bone, in character heights (negative is behind, below, inward).
/// The anchor rides the bone's first joint.
struct Anchor {
    bone: Bone,
    along: f64,
    front: f64,
    up: f64,
    out: f64,
}

const fn anchor(bone: Bone, along: f64, front: f64, up: f64) -> Anchor {
    out_anchor(bone, along, front, up, 0.)
}

/// An [`Anchor`] that also sits `out` from the middle (MU-100: the
/// torso's muscles hang off bones that run down the middle).
const fn out_anchor(bone: Bone, along: f64, front: f64, up: f64, out: f64) -> Anchor {
    Anchor {
        bone,
        along,
        front,
        up,
        out,
    }
}

/// One muscle to add: its name (the side's suffix is added), its two
/// ends and its radius in character heights.
struct RigMuscle {
    name: &'static str,
    start: Anchor,
    end: Anchor,
    radius: f64,
}

/// MU-40: the bicep in front of the upper arm, ending a little way down
/// the front of the forearm; the tricep behind it, ending on the back of
/// the elbow. Bending the elbow brings the bicep's ends together and
/// pulls the tricep's apart.
const ARM_MUSCLES: usize = 2;

/// MU-80, MU-100: every muscle Add Body Muscles makes, per side; the
/// first [`ARM_MUSCLES`] are Add Arm Muscles' two. Each ends past the
/// next joint, on the side that joint folds towards or away from, so
/// folding it changes the muscle's length (MU-103).
const BODY_MUSCLES: [RigMuscle; 15] = [
    RigMuscle {
        name: "Bicep",
        start: anchor(UPPER_ARM, 0.12, 0.014, 0.),
        // On the bone itself, so twisting the forearm about its own
        // length leaves the bicep alone (Mac QA, part B step 6).
        end: anchor(FOREARM, 0.22, 0., 0.),
        radius: 0.018,
    },
    RigMuscle {
        name: "Tricep",
        start: anchor(UPPER_ARM, 0.12, -0.014, 0.),
        // The point of the elbow: it sticks out past the joint, so it
        // swings away from the shoulder as the elbow folds.
        end: anchor(FOREARM, -0.12, 0., 0.),
        radius: 0.016,
    },
    // Top and underside of the forearm, each ending on its side of the
    // hand: tipping the hand up shortens the top one.
    RigMuscle {
        name: "Forearm_Top",
        start: anchor(FOREARM, 0.08, 0., 0.01),
        end: anchor(HAND, 0.15, 0., 0.009),
        radius: 0.012,
    },
    RigMuscle {
        name: "Forearm_Under",
        start: anchor(FOREARM, 0.08, 0., -0.01),
        end: anchor(HAND, 0.15, 0., -0.009),
        radius: 0.012,
    },
    // The front of the thigh ends on the kneecap, which moves away as
    // the knee folds; the back ends down the back of the shin, which
    // comes closer.
    RigMuscle {
        name: "Thigh_Front",
        start: anchor(THIGH, 0.12, 0.024, 0.),
        end: anchor(SHIN, 0.06, 0.02, 0.),
        radius: 0.03,
    },
    RigMuscle {
        name: "Thigh_Back",
        start: anchor(THIGH, 0.12, -0.022, 0.),
        end: anchor(SHIN, 0.2, -0.012, 0.),
        radius: 0.026,
    },
    // Ends on the heel, behind the ankle: pointing the toes lifts it.
    RigMuscle {
        name: "Calf",
        start: anchor(SHIN, 0.08, -0.016, 0.),
        end: anchor(FOOT, -0.3, 0., 0.),
        radius: 0.022,
    },
    // From the chest to the front of the upper arm: bringing the arm
    // forward or down shortens it.
    RigMuscle {
        name: "Pectoral",
        start: anchor(CHEST, 0.35, 0.04, -0.02),
        end: anchor(UPPER_ARM, 0.2, 0.01, 0.),
        radius: 0.02,
    },
    // MU-100 (stage 3), torso, neck and jaw. Over the top of the
    // shoulder to the outside of the upper arm: raising the arm shortens
    // it.
    RigMuscle {
        name: "Deltoid",
        start: anchor(SHOULDER, 0.6, 0., 0.02),
        end: anchor(UPPER_ARM, 0.4, 0., 0.008),
        radius: 0.018,
    },
    // Back of the neck to the top of the shoulder: shrugging shortens it.
    RigMuscle {
        name: "Trapezius",
        start: out_anchor(NECK, 0.3, -0.015, 0., 0.012),
        end: anchor(SHOULDER, 0.75, -0.006, 0.014),
        radius: 0.014,
    },
    // Middle of the back to under the upper arm: raising the arm
    // stretches it.
    RigMuscle {
        name: "Lat",
        start: out_anchor(BACK, 0.3, -0.045, 0., 0.04),
        end: anchor(UPPER_ARM, 0.15, -0.006, -0.012),
        radius: 0.022,
    },
    // Back of the hips to the back of the thigh: swinging the leg back
    // shortens it.
    RigMuscle {
        name: "Glute",
        start: out_anchor(HIPS, 0.5, -0.045, 0., 0.03),
        end: anchor(THIGH, 0.3, -0.02, 0.),
        radius: 0.026,
    },
    // Front of the chest to the front of the hips, either side of the
    // middle: bending forward shortens it.
    RigMuscle {
        name: "Abs",
        start: out_anchor(UPPER_CHEST, 0., 0.065, 0., 0.022),
        end: out_anchor(HIPS, 0.3, 0.06, 0., 0.02),
        radius: 0.016,
    },
    // The top of the breastbone to behind the ear: turning or tipping
    // the head changes it. The head's bone points forward, from its base
    // to the face, so "behind" is back along it.
    RigMuscle {
        name: "Neck",
        start: out_anchor(UPPER_CHEST, 1., 0.05, 0., 0.014),
        end: out_anchor(HEAD, -0.05, 0., 0., 0.03),
        radius: 0.009,
    },
    // The cheekbone down to the back corner of the jaw: opening the
    // mouth stretches it. The jaw's bone points forward too.
    RigMuscle {
        name: "Jaw",
        start: out_anchor(HEAD, 0.4, 0., -0.005, 0.035),
        end: out_anchor(JAW, -0.1, 0., -0.015, 0.03),
        radius: 0.007,
    },
];

/// Where item `id` sits in the setup (rest) pose: muscles are placed and
/// measured there (MU-12), whatever pose or frame is showing, and nothing
/// in the scene has to be re-posed to do it.
fn rest_pos(scene: &Scene, id: u64) -> DVec3 {
    rest_world(scene, id).w_axis.truncate()
}

fn rest_world(scene: &Scene, id: u64) -> DMat4 {
    crate::skin::setup_world(scene, id)
        .or_else(|_| scene.world_matrix(id))
        .unwrap_or(DMat4::IDENTITY)
}

/// Moves anchor `id` (an unanimated locator under `parent`) so that it
/// sits at `at` in the setup pose.
fn put_at_rest(scene: &mut Scene, id: u64, parent: Option<u64>, at: DVec3) {
    let local = match parent {
        Some(p) => rest_world(scene, p).inverse().transform_point3(at),
        None => at,
    };
    if let Some(item) = scene.item_mut(id) {
        item.transform.translation = local;
    }
}

/// A new anchor locator under `parent`, at `at` in the setup pose.
fn add_anchor(
    scene: &mut Scene,
    kind: LocatorKind,
    name: &str,
    parent: Option<u64>,
    at: DVec3,
) -> Result<u64> {
    let id = cr::add_locator(scene, kind, name, parent, at)?;
    put_at_rest(scene, id, parent, at);
    Ok(id)
}

/// Sets muscle `item`'s Rest Length to its ends' distance in the setup
/// pose (Add Muscle measures the pose that is showing).
fn rest_length_from_setup(scene: &mut Scene, item: u64) -> Result<()> {
    let Some((op, mut v)) = muscle::muscle_op(scene, item) else {
        return Ok(());
    };
    v.rest_length = rest_pos(scene, v.start).distance(rest_pos(scene, v.end));
    write_op(scene, item, op, MUSCLE_OP, to_value(&v)?)
}

/// How much of a unit direction must be left across a bone for "across"
/// to mean anything: less is rounding error, which would point anywhere.
const ACROSS_MIN: f64 = 1e-3;

/// `dir` (unit length) with its part along `along` removed, unit length;
/// `None` when (next to) nothing is left.
fn across(dir: DVec3, along: DVec3) -> Option<DVec3> {
    let left = dir - along * dir.dot(along);
    (left.length() > ACROSS_MIN).then(|| left.normalize())
}

/// The rig's joint with `role` (`{s}` filled in), if it is built.
fn joint(scene: &Scene, rig: &CharacterRig, role: &str, side: &str) -> Result<u64> {
    rig.joint(&role.replace("{s}", side))
        .filter(|j| scene.item(*j).is_some())
        .ok_or_else(|| "Build the skeleton first (Rig tab ▸ Build Skeleton)".to_string())
}

/// Away from the body's middle towards `side`: the rig's own X, turned
/// to whichever way that side's shoulder lies.
fn outward(scene: &Scene, rig: &CharacterRig, side: &str, root_world: &DMat4) -> Result<DVec3> {
    let x = root_world.x_axis.truncate().normalize_or(DVec3::X);
    let shoulder = rest_pos(scene, joint(scene, rig, "shoulder.{s}.base", side)?);
    let middle = rest_pos(scene, joint(scene, rig, "spine.C.chest", side)?);
    Ok(if (shoulder - middle).dot(x) < 0. {
        -x
    } else {
        x
    })
}

/// The joint an anchor rides and its place in the world.
fn place(
    scene: &Scene,
    rig: &CharacterRig,
    a: &Anchor,
    side: &str,
    root_world: &DMat4,
    outward: DVec3,
) -> Result<(u64, DVec3)> {
    let from = joint(scene, rig, a.bone.0, side)?;
    let to = joint(scene, rig, a.bone.1, side)?;
    let (p, q) = (rest_pos(scene, from), rest_pos(scene, to));
    let Some(d) = (q - p).try_normalize() else {
        return Err("Two of the rig's joints are in the same place".into());
    };
    let height = rig.reference_size;
    let mut at = p + d * ((q - p).length() * a.along);
    // "In front" of a bone: the rig's forward (its own +Z,
    // operandi.acs.rigAdd), square to the bone; "up" likewise.
    for (amount, axis) in [
        (a.front, root_world.z_axis.truncate()),
        (a.up, root_world.y_axis.truncate()),
        (a.out, outward),
    ] {
        if amount != 0. {
            let Some(side) = across(axis.normalize_or(DVec3::Z), d) else {
                return Err(
                    "A limb points straight forward or up, so its front can't be told".into(),
                );
            };
            at += side * (height * amount);
        }
    }
    Ok((from, at))
}

/// MU-40, MU-41, MU-80, MU-81: adds the first `count` of the body's
/// muscles to each side of ACS3 Biped `root`, in a "Muscles" group under
/// the rig, and attaches every muscle in the group to every mesh bound
/// to the rig. Muscles that are already there are left alone. Returns
/// (muscles added, meshes attached to).
fn add_muscles(scene: &mut Scene, root: u64, count: usize, what: &str) -> Result<(usize, usize)> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    if !rig.is_acs3() {
        return Err(format!("{what} works on an ACS3 Biped rig"));
    }
    let root_world = rest_world(scene, root);
    let height = rig.reference_size;
    // Everything is worked out before anything is added.
    let mut plan = Vec::new();
    for (side, suffix) in [("L", "_L"), ("R", "_R")] {
        let outward = outward(scene, &rig, side, &root_world)?;
        for m in &BODY_MUSCLES[..count] {
            let start = place(scene, &rig, &m.start, side, &root_world, outward)?;
            let end = place(scene, &rig, &m.end, side, &root_world, outward)?;
            plan.push((format!("{}{suffix}", m.name), start, end, height * m.radius));
        }
    }
    let group = match scene
        .items
        .iter()
        .find(|i| i.parent == Some(root) && i.is_group_locator() && i.name == MUSCLES_GROUP)
    {
        Some(g) => g.id,
        None => {
            let at = cr::world_pos(scene, root);
            cr::add_locator(scene, LocatorKind::Group, MUSCLES_GROUP, Some(root), at)?
        }
    };
    let mut made = 0;
    for (name, (start_joint, start_at), (end_joint, end_at), radius) in plan {
        if scene
            .items
            .iter()
            .any(|i| i.parent == Some(group) && i.name == name)
        {
            continue;
        }
        // The anchors ride the joints, so the muscle follows the limb.
        let start = add_anchor(
            scene,
            LocatorKind::Group,
            &format!("{name} Start"),
            Some(start_joint),
            start_at,
        )?;
        let end = add_anchor(
            scene,
            LocatorKind::Group,
            &format!("{name} End"),
            Some(end_joint),
            end_at,
        )?;
        let id = add_muscle(
            scene,
            &name,
            MuscleValues {
                start,
                end,
                radius,
                // MU-110: a rig's muscles sit close together.
                collide: true,
                ..Default::default()
            },
        )?;
        scene.item_mut(id).expect("made").parent = Some(group);
        rest_length_from_setup(scene, id)?;
        made += 1;
    }
    // Every muscle of the rig, so a mesh bound later gets them all.
    let all: Vec<u64> = scene
        .items
        .iter()
        .filter(|i| i.parent == Some(group) && muscle::is_muscle(i))
        .map(|i| i.id)
        .collect();
    let mut attached = 0;
    for mesh in cr::bound_meshes(scene, &rig) {
        // Reach scales with the character like the radii do.
        let fresh = muscle::push_op(scene, mesh).is_none();
        if attach(scene, mesh, &all)? > 0 {
            attached += 1;
            if fresh && let Some((op, mut v)) = muscle::push_op(scene, mesh) {
                v.reach = height * 0.017;
                write_op(scene, mesh, op, PUSH_OP, to_value(&v)?)?;
            }
        }
    }
    Ok((made, attached))
}

/// MU-40: a bicep and a tricep on each arm of ACS3 Biped `root`.
pub fn add_arm_muscles(scene: &mut Scene, root: u64) -> Result<(usize, usize)> {
    add_muscles(scene, root, ARM_MUSCLES, "Add Arm Muscles")
}

/// MU-80: the whole set on each side of ACS3 Biped `root`.
pub fn add_body_muscles(scene: &mut Scene, root: u64) -> Result<(usize, usize)> {
    add_muscles(scene, root, BODY_MUSCLES.len(), "Add Body Muscles")
}

// ------------------------------------------------------------ mirror

/// `name` with its side swapped: the last `_L` or `_R` that ends a word
/// ("Bicep_L Start" gives "Bicep_R Start"). `None` when it names no side.
pub fn other_side(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    (0..bytes.len().saturating_sub(1)).rev().find_map(|i| {
        let swapped = match &bytes[i..i + 2] {
            b"_L" => "_R",
            b"_R" => "_L",
            _ => return None,
        };
        let ends_word = bytes.get(i + 2).is_none_or(|c| !c.is_ascii_alphanumeric());
        ends_word.then(|| format!("{}{swapped}{}", &name[..i], &name[i + 2..]))
    })
}

/// The name of `name`'s twin: the other side's, or with " Mirror" added
/// or taken off when it names no side.
fn twin_name(name: &str) -> String {
    other_side(name).unwrap_or_else(|| match name.strip_suffix(" Mirror") {
        Some(plain) => plain.to_string(),
        None => format!("{name} Mirror"),
    })
}

/// The character rig `item` belongs to: the one that owns it or one of
/// its parents, or whose root is above it.
fn rig_of(scene: &Scene, item: u64) -> Option<CharacterRig> {
    let mut at = Some(item);
    let mut steps = 0;
    while let Some(id) = at {
        if let Some(rig) = scene
            .character_rigs()
            .iter()
            .find(|r| r.root == id || r.owns(id))
        {
            return Some(rig.clone());
        }
        at = scene.item(id).and_then(|i| i.parent);
        steps += 1;
        if steps > 10_000 {
            break;
        }
    }
    None
}

/// The plane muscles mirror across: the rig root's own X = 0, or the
/// world's without a rig.
struct Plane(DMat4);
impl Plane {
    fn mirrored(&self, p: DVec3) -> DVec3 {
        let mut local = self.0.inverse().transform_point3(p);
        local.x = -local.x;
        self.0.transform_point3(local)
    }
    fn holds(&self, p: DVec3) -> bool {
        self.0.inverse().transform_point3(p).x.abs() < 1e-6
    }
}

/// The rig joint on the other side of `item`, when `item` is one of the
/// rig's own with a side; `item` itself for one on the centre.
fn rig_twin(rig: Option<&CharacterRig>, item: u64) -> Option<u64> {
    let rig = rig?;
    let role = rig.role_of(item)?;
    let swapped = if role.contains(".L.") {
        role.replacen(".L.", ".R.", 1)
    } else if role.contains(".R.") {
        role.replacen(".R.", ".L.", 1)
    } else {
        return Some(item);
    };
    rig.joints
        .iter()
        .chain(&rig.guides)
        .find(|p| p.role == swapped)
        .map(|p| p.item)
}

/// The item that stands on the other side for end item `item`: the
/// rig's own twin joint; an item on the mirror plane itself; else an
/// anchor with the twin's name under the twin of its parent, moved to
/// the mirrored place, or made there.
fn end_twin(
    scene: &mut Scene,
    rig: Option<&CharacterRig>,
    plane: &Plane,
    item: u64,
) -> Result<u64> {
    if let Some(twin) = rig_twin(rig, item) {
        return Ok(twin);
    }
    let source = scene
        .item(item)
        .ok_or("The muscle's Start or End is gone")?;
    let at = rest_pos(scene, item);
    let named = other_side(&source.name);
    if named.is_none() && plane.holds(at) {
        return Ok(item);
    }
    let name = twin_name(&source.name);
    let kind = source.locator.unwrap_or(LocatorKind::Group);
    let parent = source.parent.map(|p| {
        rig_twin(rig, p).unwrap_or_else(|| {
            // A parent outside the rig: its other-side sibling by name.
            let (grand, wanted) = match scene.item(p) {
                Some(i) => (i.parent, other_side(&i.name)),
                None => (None, None),
            };
            wanted
                .and_then(|w| {
                    scene
                        .items
                        .iter()
                        .find(|i| i.parent == grand && i.name == w)
                        .map(|i| i.id)
                })
                .unwrap_or(p)
        })
    });
    let to = plane.mirrored(at);
    let existing = scene
        .items
        .iter()
        .find(|i| i.id != item && i.parent == parent && i.name == name)
        .map(|i| i.id);
    match existing {
        Some(id) => {
            put_at_rest(scene, id, parent, to);
            Ok(id)
        }
        None => add_anchor(scene, kind, &name, parent, to),
    }
}

/// MU-82 Mirror Muscle: makes muscle `item`'s twin on the other side, or
/// brings an existing twin up to date: the same values, between the
/// mirrored Start and End. A new twin is attached to the meshes the
/// muscle pushes. Returns the twin's id.
pub fn mirror(scene: &mut Scene, item: u64) -> Result<u64> {
    let (_, v) = muscle::muscle_op(scene, item).ok_or("Select a muscle to mirror")?;
    let source = scene.item(item).expect("it has a Muscle step");
    let (name, parent) = (source.name.clone(), source.parent);
    let look = source.common.extras.draw_options.clone();
    if scene.item(v.start).is_none() || scene.item(v.end).is_none() {
        return Err(format!(
            "{name} needs a Start and an End before it can be mirrored"
        ));
    }
    let rig = rig_of(scene, item)
        .or_else(|| rig_of(scene, v.start))
        .or_else(|| rig_of(scene, v.end));
    let plane = Plane(match &rig {
        Some(r) => rest_world(scene, r.root),
        None => DMat4::IDENTITY,
    });
    let on_plane = |scene: &Scene, id: u64| {
        rig_twin(rig.as_ref(), id) == Some(id)
            || (other_side(&scene.item(id).expect("checked").name).is_none()
                && plane.holds(rest_pos(scene, id)))
    };
    if on_plane(scene, v.start) && on_plane(scene, v.end) {
        return Err(format!(
            "{name} runs along the middle: it has no other side to mirror to"
        ));
    }
    let start = end_twin(scene, rig.as_ref(), &plane, v.start)?;
    let end = end_twin(scene, rig.as_ref(), &plane, v.end)?;
    let values = MuscleValues {
        start,
        end,
        ..v.clone()
    };
    let wanted = twin_name(&name);
    let existing = scene
        .items
        .iter()
        .find(|i| i.id != item && i.parent == parent && i.name == wanted && muscle::is_muscle(i))
        .map(|i| i.id);
    let twin = match existing {
        Some(id) => id,
        None => {
            let id = add_muscle(scene, &wanted, values.clone())?;
            let made = scene.item_mut(id).expect("made");
            made.parent = parent;
            made.common.extras.draw_options = look;
            // The meshes the muscle pushes get its twin too.
            let skins: Vec<u64> = scene
                .items
                .iter()
                .filter(|i| {
                    muscle::push_op(scene, i.id).is_some_and(|(_, p)| p.muscles.contains(&item))
                })
                .map(|i| i.id)
                .collect();
            for skin in skins {
                attach(scene, skin, &[id])?;
            }
            id
        }
    };
    // The same values, Rest Length included (add_muscle measured its own).
    let (op, _) = muscle::muscle_op(scene, twin).ok_or("The twin's Muscle step is gone")?;
    write_op(scene, twin, op, MUSCLE_OP, to_value(&values)?)?;
    Ok(twin)
}

/// The handler for the rig's muscle commands.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.muscle.addArmMuscles" | "operandi.muscle.addBodyMuscles" => {
            let root = crate::character_rig_commands::target_rig(&e.scene, a)?;
            let body = name.ends_with("addBodyMuscles");
            let label = if body {
                "Add Body Muscles"
            } else {
                "Add Arm Muscles"
            };
            e.anim_step(label, |e| {
                let (made, attached) = if body {
                    add_body_muscles(&mut e.scene, root)?
                } else {
                    add_arm_muscles(&mut e.scene, root)?
                };
                Ok(made > 0 || attached > 0)
            })?;
            Ok(None)
        }
        "operandi.muscle.mirror" => {
            let muscles = match ids(a, "muscles")? {
                Some(m) => m,
                None => match id_arg(a, "item")? {
                    Some(m) => vec![m],
                    None => mc::selected_muscles(&e.scene),
                },
            };
            if muscles.is_empty() {
                return Err("Select a muscle to mirror".into());
            }
            for &m in &muscles {
                if !e.scene.item(m).is_some_and(muscle::is_muscle) {
                    return Err(format!("ItemData {m} isn't a muscle"));
                }
            }
            e.anim_step("Mirror Muscle", |e| {
                let before = e.scene.clone();
                for &m in &muscles {
                    mirror(&mut e.scene, m)?;
                }
                Ok(e.scene != before)
            })?;
            Ok(None)
        }
        _ => Err(format!("Unknown muscle command {name}")),
    }
}
