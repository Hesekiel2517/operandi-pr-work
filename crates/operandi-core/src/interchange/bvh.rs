//! BVH motion capture import (Biovision Hierarchy, plain text): the
//! skeleton becomes joints (with their names and hierarchy) and the motion
//! becomes keys, one per frame, so the Auto Rig can retarget it
//! (acs3_retarget.rs). Written from the public BVH format description; a
//! general interchange format, not Modo behaviour.
//!
//! Each joint's `OFFSET` is its place under its parent; its channels key
//! its own Position (when it has position channels, which replace the
//! offset, as most writers mean them) and Rotation. A joint's rotation
//! channels, listed `Zrotation Xrotation Yrotation`, turn it by
//! `Rz · Rx · Ry`, which is the item rotation order that turns Y first:
//! the joint gets that order, so its keys are the file's own numbers (in
//! radians). `End Site`s become end joints, so the last bones have a
//! length. Both BVH and Operandi are right-handed with Y up.
//!
//! PROVISIONAL (BVH-Q01, BVH-Q02 in docs/SPECIFICATION_QUESTIONS.md): BVH
//! has no unit; a skeleton taller than `CENTIMETRE_GUESS` units is read
//! as centimetres, otherwise as metres. The scene takes the file's frame
//! rate (rounded to a common rate) and range.
use crate::locator::LocatorKind;
use crate::time_tick::{FrameRate, Tick};
use crate::{Result, RotationOrder, Scene, Transform};
use glam::DVec3;

/// A rest skeleton taller than this many file units is read as
/// centimetres (a person is under 3 m; in centimetres over 100).
const CENTIMETRE_GUESS: f64 = 10.;

/// Most frames read (a day at 120 fps).
const MAX_FRAMES: usize = 10_368_000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Chan {
    Pos(usize),
    Rot(usize),
}

struct Joint {
    name: String,
    parent: Option<usize>,
    offset: DVec3,
    channels: Vec<Chan>,
}

struct Parsed {
    joints: Vec<Joint>,
    frame_time: f64,
    frames: Vec<Vec<f64>>,
}

fn channel(word: &str) -> Result<Chan> {
    Ok(match word.to_ascii_lowercase().as_str() {
        "xposition" => Chan::Pos(0),
        "yposition" => Chan::Pos(1),
        "zposition" => Chan::Pos(2),
        "xrotation" => Chan::Rot(0),
        "yrotation" => Chan::Rot(1),
        "zrotation" => Chan::Rot(2),
        other => return Err(format!("BVH: unknown channel {other}")),
    })
}

fn number(word: Option<&str>) -> Result<f64> {
    word.and_then(|w| w.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            format!(
                "BVH: expected a number, found {}",
                word.unwrap_or("the end")
            )
        })
}

/// Reads the `HIERARCHY` section; `words` stops after `MOTION`.
fn hierarchy<'a>(words: &mut impl Iterator<Item = &'a str>) -> Result<Vec<Joint>> {
    let mut joints: Vec<Joint> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    // The joint the next `{` opens.
    let mut pending: Option<usize> = None;
    loop {
        let Some(word) = words.next() else {
            return Err("BVH: no MOTION section".into());
        };
        match word.to_ascii_uppercase().as_str() {
            "HIERARCHY" => {}
            "ROOT" | "JOINT" | "END" => {
                let mut name = words.next().ok_or("BVH: a joint has no name")?.to_string();
                if word.eq_ignore_ascii_case("END") {
                    let parent = stack
                        .last()
                        .map_or("Root".into(), |p| joints[*p].name.clone());
                    name = format!("{parent} End");
                }
                joints.push(Joint {
                    name,
                    parent: stack.last().copied(),
                    offset: DVec3::ZERO,
                    channels: Vec::new(),
                });
                pending = Some(joints.len() - 1);
            }
            "{" => stack.push(pending.take().ok_or("BVH: { without a joint")?),
            "}" => {
                stack.pop().ok_or("BVH: unbalanced }")?;
            }
            "OFFSET" => {
                let j = joints.last_mut().ok_or("BVH: OFFSET outside a joint")?;
                j.offset = DVec3::new(
                    number(words.next())?,
                    number(words.next())?,
                    number(words.next())?,
                );
            }
            "CHANNELS" => {
                let n = number(words.next())? as usize;
                let j = joints.last_mut().ok_or("BVH: CHANNELS outside a joint")?;
                for _ in 0..n {
                    j.channels
                        .push(channel(words.next().ok_or("BVH: missing channel")?)?);
                }
            }
            "MOTION" => break,
            other => return Err(format!("BVH: unexpected {other}")),
        }
    }
    if joints.is_empty() {
        return Err("BVH: no joints".into());
    }
    Ok(joints)
}

fn parse(text: &str) -> Result<Parsed> {
    let mut words = text.split_whitespace();
    let joints = hierarchy(&mut words)?;
    let mut frame_count = None;
    let mut frame_time = None;
    while frame_count.is_none() || frame_time.is_none() {
        match words.next() {
            Some(w) if w.eq_ignore_ascii_case("Frames:") => {
                frame_count = Some(number(words.next())? as usize);
            }
            Some(w) if w.eq_ignore_ascii_case("Frame") => {
                let _time = words.next();
                frame_time = Some(number(words.next())?);
            }
            Some(other) => return Err(format!("BVH: unexpected {other} in MOTION")),
            None => return Err("BVH: MOTION has no Frames or Frame Time".into()),
        }
    }
    let count = frame_count.unwrap_or(0).min(MAX_FRAMES);
    let per_frame: usize = joints.iter().map(|j| j.channels.len()).sum();
    let mut frames = Vec::with_capacity(count);
    for _ in 0..count {
        let mut row = Vec::with_capacity(per_frame);
        for _ in 0..per_frame {
            row.push(number(words.next())?);
        }
        frames.push(row);
    }
    let frame_time = frame_time.unwrap_or(1. / 30.);
    if frame_time <= 0. {
        return Err("BVH: Frame Time must be above 0".into());
    }
    Ok(Parsed {
        joints,
        frame_time,
        frames,
    })
}

/// The item rotation order matching a joint's rotation channels.
fn order_of(channels: &[Chan]) -> RotationOrder {
    let axes: Vec<usize> = channels
        .iter()
        .filter_map(|c| match c {
            Chan::Rot(a) => Some(*a),
            Chan::Pos(_) => None,
        })
        .collect();
    // The file lists the outermost turn first; the order names the first
    // turn applied first.
    match axes.as_slice() {
        [2, 1, 0] => RotationOrder::Xyz,
        [1, 2, 0] => RotationOrder::Xzy,
        [2, 0, 1] => RotationOrder::Yxz,
        [0, 2, 1] => RotationOrder::Yzx,
        [1, 0, 2] => RotationOrder::Zxy,
        [0, 1, 2] => RotationOrder::Zyx,
        _ => RotationOrder::Xyz,
    }
}

/// Metres per file unit, guessed from the rest skeleton's height.
fn unit_scale(joints: &[Joint]) -> f64 {
    let mut world = vec![DVec3::ZERO; joints.len()];
    for (i, j) in joints.iter().enumerate() {
        world[i] = j.parent.map_or(DVec3::ZERO, |p| world[p]) + j.offset;
    }
    let (lo, hi) = world.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p.y), hi.max(p.y))
    });
    if hi - lo > CENTIMETRE_GUESS { 0.01 } else { 1. }
}

/// Reads a BVH file into a scene of joints with keys.
pub(super) fn import(bytes: &[u8], notes: &mut Vec<String>) -> Result<Scene> {
    let text = std::str::from_utf8(bytes).map_err(|_| "BVH: the file isn't text")?;
    let parsed = parse(text)?;
    let scale = unit_scale(&parsed.joints);
    if scale != 1. {
        notes.push("BVH read as centimetres".into());
    }
    let mut scene = Scene::default();
    let mut ids = Vec::with_capacity(parsed.joints.len());
    for j in &parsed.joints {
        let id = scene.add_group_locator_named(Some(j.name.clone()))?;
        let item = scene.item_mut(id).expect("made");
        item.locator = Some(LocatorKind::Joint);
        item.parent = j.parent.map(|p| ids[p]);
        let mut transform = Transform {
            translation: j.offset * scale,
            ..Default::default()
        };
        transform.set_rotation_order(order_of(&j.channels));
        item.transform = transform;
        ids.push(id);
    }
    set_time(&mut scene, &parsed);
    key_motion(&mut scene, &parsed, &ids, scale);
    let now = scene.time.current;
    crate::animation::pose(&mut scene, now);
    Ok(scene)
}

/// The scene's rate and range from the file's.
fn set_time(scene: &mut Scene, parsed: &Parsed) {
    let rate = FrameRate::from_f64((1. / parsed.frame_time).round());
    scene.time.rate = rate;
    scene.time.start = Tick::ZERO;
    let last = parsed.frames.len().saturating_sub(1) as f64 * parsed.frame_time;
    scene.time.end = Tick::from_seconds(last);
    scene.time.current = Tick::ZERO;
}

/// A key on every frame for every channel of every joint.
fn key_motion(scene: &mut Scene, parsed: &Parsed, ids: &[u64], scale: f64) {
    use crate::anim_curve::Curve;
    use crate::animation::{AnimChannel, ChannelKey};
    let mut column = 0;
    for (j, id) in parsed.joints.iter().zip(ids) {
        for c in &j.channels {
            let (name, factor) = match c {
                Chan::Pos(a) => (["pos.X", "pos.Y", "pos.Z"][*a], scale),
                Chan::Rot(a) => (["rot.X", "rot.Y", "rot.Z"][*a], 1f64.to_radians()),
            };
            let mut curve = Curve::default();
            for (f, row) in parsed.frames.iter().enumerate() {
                let t = Tick::from_seconds(f as f64 * parsed.frame_time);
                curve.set(t, row[column] * factor);
            }
            let key = ChannelKey::new(*id, name);
            let rest = crate::animation::read(scene, &key).unwrap_or(0.);
            scene
                .animation
                .channels
                .insert(key, AnimChannel { curve, rest });
            column += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "HIERARCHY
ROOT Hips
{
  OFFSET 0 90 0
  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
  JOINT LeftUpLeg
  {
    OFFSET 10 0 0
    CHANNELS 3 Zrotation Xrotation Yrotation
    End Site
    {
      OFFSET 0 -45 0
    }
  }
}
MOTION
Frames: 2
Frame Time: 0.0333333
0 90 0 0 0 0 0 0 0
5 90 0 0 0 90 45 0 0
";

    #[test]
    fn a_bvh_becomes_keyed_joints() {
        let mut notes = Vec::new();
        let scene = import(SAMPLE.as_bytes(), &mut notes).unwrap();
        let names: Vec<&str> = scene.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Hips", "LeftUpLeg", "LeftUpLeg End"]);
        assert!(scene.items.iter().all(|i| i.is_joint()));
        let hips = scene.items[0].id;
        assert_eq!(scene.items[1].parent, Some(hips));
        // Centimetres: 90 units of hip height.
        assert_eq!(notes, ["BVH read as centimetres"]);
        assert!((scene.items[1].transform.translation.x - 0.1).abs() < 1e-12);
        assert_eq!(
            scene.items[0].transform.rotation_order(),
            RotationOrder::Yxz
        );
        assert_eq!(scene.time.rate, FrameRate::FPS_30);
        // Frame 2: the hips turn 90° about Y, the leg 45° about Z.
        let late = Tick::from_seconds(0.0333333);
        let at = |id, channel| {
            let key = crate::animation::ChannelKey::new(id, channel);
            scene.animation.channels[&key].curve.value_at(late)
        };
        assert!((at(hips, "rot.Y") - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!(at(hips, "rot.X").abs() < 1e-12);
        let leg = scene.items[1].id;
        assert!((at(leg, "rot.Z") - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
        let x = crate::animation::ChannelKey::new(hips, "pos.X");
        assert!((scene.animation.channels[&x].curve.value_at(late) - 0.05).abs() < 1e-12);
    }

    #[test]
    fn rotation_orders_follow_the_channel_list() {
        let rot = |a| Chan::Rot(a);
        assert_eq!(order_of(&[rot(2), rot(0), rot(1)]), RotationOrder::Yxz);
        assert_eq!(order_of(&[rot(2), rot(1), rot(0)]), RotationOrder::Xyz);
    }

    #[test]
    fn broken_files_are_refused() {
        let mut notes = Vec::new();
        assert!(import(b"HIERARCHY\nROOT A\n{\n", &mut notes).is_err());
        assert!(import(b"nonsense", &mut notes).is_err());
    }
}
