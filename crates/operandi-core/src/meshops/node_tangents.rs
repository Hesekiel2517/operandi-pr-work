//! The tangents of a Bezier Nodes step's nodes (SPB-40..44): user channels
//! on each node item, so they show in its properties, take keys and have a
//! setup value like its place. Each is a world offset from the node; turning
//! or scaling the node leaves it alone (SPB-44).
use crate::animation::{AnimChannel, ChannelKey, TRANSFORM_CHANNELS};
use crate::meshops::meshop_spline_nodes::{is_node_step, own_values};
use crate::rig::{UserChannel, UserType};
use crate::{Editor, Result, Scene};
use glam::DVec3;
use std::collections::BTreeMap;

pub const IN: &str = "inTangent";
pub const OUT: &str = "outTangent";
pub const BREAK: &str = "break";
const PARTS: [&str; 3] = ["X", "Y", "Z"];

fn channel(item: u64, name: &str, display: &str, ty: UserType, mode: &str) -> UserChannel {
    UserChannel {
        item,
        name: name.into(),
        display: display.into(),
        ty,
        mode: mode.into(),
        default: 0.,
        min: None,
        max: None,
        choices: Vec::new(),
        values: BTreeMap::new(),
        text: String::new(),
    }
}

/// Gives node `item` its tangents, `out` one way and as far the other way,
/// as its setup values too.
pub(crate) fn add_tangents(scene: &mut Scene, item: u64, out: DVec3) -> Result<()> {
    for (name, display, v) in [
        (IN, "Incoming Tangent", -out),
        (OUT, "Outgoing Tangent", out),
    ] {
        let mut made = channel(item, name, display, UserType::Distance, "xyz");
        for (k, part) in PARTS.iter().enumerate() {
            made.values.insert((*part).into(), v[k]);
            scene.animation.channels.insert(
                ChannelKey::new(item, &format!("{name}.{part}")),
                AnimChannel {
                    curve: Default::default(),
                    rest: v[k],
                },
            );
        }
        scene.animation.rig.user.push(made);
    }
    let split = channel(item, BREAK, "Break", UserType::Boolean, "scalar");
    scene.animation.rig.user.push(split);
    Ok(())
}

/// Whether `item` has tangents.
pub fn has_tangents(scene: &Scene, item: u64) -> bool {
    let rig = &scene.animation.rig;
    rig.user_channel(item, &format!("{IN}.X")).is_some()
}

/// Whether the two tangents of `item` are set by themselves (SPB-43).
pub fn broken(scene: &Scene, item: u64) -> bool {
    let rig = &scene.animation.rig;
    let own = rig.user_channel(item, BREAK).and_then(|c| c.get(BREAK));
    own.is_some_and(|v| v >= 0.5)
}

/// The incoming and the outgoing tangent of `item` as offsets from it: the
/// `setup` ones or those now. Not broken, only the incoming one counts and
/// the other is its mirror (SPB-43).
pub fn tangents(scene: &Scene, item: u64, setup: bool) -> [DVec3; 2] {
    let animation = &scene.animation;
    let one = |name: &str| {
        DVec3::from_array(PARTS.map(|part| {
            let channel = format!("{name}.{part}");
            let user = animation.rig.user_channel(item, &channel);
            let now = user.and_then(|c| c.get(&channel)).unwrap_or(0.);
            if !setup {
                return now;
            }
            let own = animation.channels.get(&ChannelKey::new(item, &channel));
            own.map_or(now, |c| c.rest)
        }))
    };
    let arriving = one(IN);
    if broken(scene, item) {
        [arriving, one(OUT)]
    } else {
        [arriving, -arriving]
    }
}

/// Sets one tangent of `item`; not broken, the other becomes its mirror
/// (ours, SPB-43: either side sets both). No undo step.
pub(crate) fn set_tangent(scene: &mut Scene, item: u64, outgoing: bool, to: DVec3) -> Result<()> {
    if !to.is_finite() {
        return Err("The tangent must be a number".into());
    }
    if !has_tangents(scene, item) {
        return Err("The item has no tangents".into());
    }
    let both = !broken(scene, item);
    for (name, is_out) in [(IN, false), (OUT, true)] {
        if !both && is_out != outgoing {
            continue;
        }
        let v = if is_out == outgoing { to } else { -to };
        for (k, part) in PARTS.iter().enumerate() {
            let key = ChannelKey::new(item, &format!("{name}.{part}"));
            crate::animation::write(scene, &key, v[k])?;
        }
    }
    Ok(())
}

impl Editor {
    /// Sets one tangent of node `item`, as one undo step.
    pub(crate) fn set_node_tangent(&mut self, item: u64, outgoing: bool, to: DVec3) -> Result<()> {
        self.require_idle()?;
        self.scene.refuse_locked(&[item])?;
        let before = self.scene.clone();
        set_tangent(&mut self.scene, item, outgoing, to)?;
        if self.scene.animation == before.animation {
            return Ok(());
        }
        self.record("Set Tangent".into(), before);
        Ok(())
    }
}

/// SPB-51: a copied node joins its steps right after its original, with the
/// same setup place and tangents. With the mesh copied too, the copy of the
/// mesh follows the copied nodes instead.
pub(crate) fn join_node_steps(scene: &mut Scene, made: &BTreeMap<u64, u64>) -> Result<()> {
    let mut joined = std::collections::BTreeSet::new();
    for item in &mut scene.items {
        let id = item.id;
        let copied = made.contains_key(&id);
        let Some(stack) = item.mesh_stack.as_mut().filter(|_| !copied) else {
            continue;
        };
        if !stack.ops.iter().any(|op| is_node_step(op.kind.type_id())) {
            continue;
        }
        let is_copy = made.values().any(|&c| c == id);
        for op in &mut stack.ops {
            if !is_node_step(op.kind.type_id()) {
                continue;
            }
            let Ok(nodes) = own_values(&op.kind.values()).map(|v| v.nodes) else {
                continue;
            };
            if !nodes.iter().any(|n| made.contains_key(n)) {
                continue;
            }
            joined.extend(nodes.iter().copied().filter(|n| made.contains_key(n)));
            let with: Vec<u64> = (nodes.iter())
                .flat_map(|n| match made.get(n) {
                    Some(&copy) if is_copy => vec![copy],
                    Some(&copy) => vec![*n, copy],
                    None => vec![*n],
                })
                .collect();
            let values = serde_json::Map::from_iter([("nodes".to_owned(), with.into())]);
            op.kind = op.kind.clone().with_values(&values)?;
        }
    }
    for from in joined {
        copy_setup(scene, from, made[&from]);
    }
    Ok(())
}

/// Gives `to` the setup values and the tangents of `from`. Its keys stay
/// behind, as with any other duplicate.
fn copy_setup(scene: &mut Scene, from: u64, to: u64) {
    let animation = &mut scene.animation;
    let mut user: Vec<UserChannel> = (animation.rig.user.iter())
        .filter(|c| c.item == from && [IN, OUT, BREAK].contains(&c.name.as_str()))
        .cloned()
        .collect();
    user.iter_mut().for_each(|c| c.item = to);
    let names = TRANSFORM_CHANNELS.iter().map(|n| (*n).to_owned());
    let own = user.iter().flat_map(UserChannel::channel_names);
    for name in names.chain(own).collect::<Vec<_>>() {
        let rest = animation.channels.get(&ChannelKey::new(from, &name));
        if let Some(rest) = rest.map(|c| c.rest) {
            let key = ChannelKey::new(to, &name);
            let copy = animation.channels.entry(key).or_insert(AnimChannel {
                curve: Default::default(),
                rest,
            });
            copy.rest = rest;
        }
    }
    let rig = &mut animation.rig;
    user.retain(|c| !rig.user.iter().any(|o| o.item == to && o.name == c.name));
    rig.user.extend(user);
}
