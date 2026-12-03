//! Channel wiring the Auto Rig builds (ACS3 port phase 2 step 5): the
//! links and modifiers that carry a stretch controller's scale or a panel
//! controller's user channels into the rig pieces, ACS3's channel links
//! (`chanLinks`) and Channel Modifiers (`cmMathBasic`, `cmLinearBlend`) in
//! Operandi's own pieces (RG-51, RG-60..62).
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE).
//!
//! Every piece made here carries a tag (`names["acs3"]`, the module and the
//! rig's root) so a rebuild clears its own wiring and makes it again.
use crate::Result;
use crate::rig::{Piece, UserChannel, UserType};
use crate::scene::Scene;

/// The tag on the wiring `module` makes for the rig at `root`.
pub fn tag(module: &str, root: u64) -> String {
    format!("{module}:{root}")
}

/// Deletes every piece carrying `tag`.
pub fn clear(scene: &mut Scene, tag: &str) {
    scene
        .animation
        .rig
        .pieces
        .retain(|p| p.names.get("acs3").is_none_or(|t| t != tag));
}

pub(crate) fn new_id(scene: &mut Scene) -> Result<u64> {
    if scene.next_id >= u64::MAX - 1 {
        return Err("Scene item/identity budget exhausted".into());
    }
    let id = scene.next_id;
    scene.next_id += 1;
    Ok(id)
}

fn push(scene: &mut Scene, tag: &str, mut p: Piece) -> u64 {
    p.names.insert("acs3".into(), tag.into());
    let id = p.id;
    scene.animation.rig.pieces.push(p);
    id
}

/// A direct link: `to` takes `from`'s value (RG-51).
pub fn link(scene: &mut Scene, tag: &str, from: (u64, &str), to: (u64, &str)) -> Result<u64> {
    let id = new_id(scene)?;
    let mut p = Piece::new(id, "link", to.0, vec![from.0]);
    p.names.insert("driven".into(), to.1.into());
    p.names.insert("driver".into(), from.1.into());
    p.names.insert("mode".into(), "direct".into());
    Ok(push(scene, tag, p))
}

/// An Expression modifier (RG-60) driving `to` from named inputs.
pub fn expression(
    scene: &mut Scene,
    tag: &str,
    inputs: &[(&str, u64, &str)],
    expr: &str,
    to: (u64, &str),
) -> Result<u64> {
    let id = new_id(scene)?;
    let mut p = Piece::new(id, "mod.expression", to.0, Vec::new());
    p.names.insert("driven".into(), to.1.into());
    p.names.insert("expr".into(), expr.into());
    for (name, item, channel) in inputs {
        p.names
            .insert(format!("in.{name}"), format!("{item}:{channel}"));
    }
    Ok(push(scene, tag, p))
}

/// A Math modifier (RG-62) `op` of `a` and 0 (B unwired), driving `to`:
/// ACS3's `cmMathBasic` min and max splits.
pub fn math_with_zero(
    scene: &mut Scene,
    tag: &str,
    op: &str,
    a: (u64, &str),
    to: (u64, &str),
) -> Result<u64> {
    let id = new_id(scene)?;
    let mut p = Piece::new(id, "mod.math", to.0, Vec::new());
    p.names.insert("driven".into(), to.1.into());
    p.names.insert("op".into(), op.into());
    p.names.insert("in.A".into(), format!("{}:{}", a.0, a.1));
    Ok(push(scene, tag, p))
}

/// A number written into an expression (bracketed, so a negative one
/// reads as one).
pub fn number(v: f64) -> String {
    format!("({})", crate::rig::clean(v))
}

/// One of the rig's user channels: name, label, type, default, range.
#[derive(Clone, Copy, Debug)]
pub struct Channel {
    pub name: &'static str,
    pub display: &'static str,
    pub ty: UserType,
    pub default: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// A 0..1 percentage channel.
pub const fn percent(name: &'static str, display: &'static str, default: f64) -> Channel {
    Channel {
        name,
        display,
        ty: UserType::Percentage,
        default,
        min: Some(0.),
        max: Some(1.),
    }
}

/// An angle channel (radians), unbounded.
pub const fn angle(name: &'static str, display: &'static str) -> Channel {
    Channel {
        name,
        display,
        ty: UserType::Angle,
        default: 0.,
        min: None,
        max: None,
    }
}

/// An on/off channel.
pub const fn boolean(name: &'static str, display: &'static str, default: bool) -> Channel {
    Channel {
        name,
        display,
        ty: UserType::Boolean,
        default: if default { 1. } else { 0. },
        min: None,
        max: None,
    }
}

/// Makes user channel `c` on `item`, or brings an existing one's label,
/// type and range up to date, keeping its value and keys.
pub fn ensure_channel(scene: &mut Scene, item: u64, c: Channel) {
    let user = &mut scene.animation.rig.user;
    match user.iter_mut().find(|u| u.item == item && u.name == c.name) {
        Some(u) => {
            u.display = c.display.into();
            u.ty = c.ty;
            u.min = c.min;
            u.max = c.max;
            if u.default != c.default {
                // The value stays what it was: a changed default would
                // otherwise move every channel left at the old one.
                let now = u.values.get("").copied().unwrap_or(u.default);
                u.default = c.default;
                if now == c.default {
                    u.values.remove("");
                } else {
                    u.values.insert(String::new(), now);
                }
            }
        }
        None => user.push(UserChannel {
            item,
            name: c.name.into(),
            display: c.display.into(),
            ty: c.ty,
            mode: "scalar".into(),
            default: c.default,
            min: c.min,
            max: c.max,
            choices: Vec::new(),
            values: Default::default(),
            text: String::new(),
        }),
    }
}

/// A user channel's value now (`None` when the item has no such channel).
pub fn value(scene: &Scene, item: u64, name: &str) -> Option<f64> {
    scene
        .animation
        .rig
        .user_channel(item, name)
        .and_then(|u| u.get(name))
}
