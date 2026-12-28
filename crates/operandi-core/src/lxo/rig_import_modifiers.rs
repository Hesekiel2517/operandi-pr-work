//! LXO import: modifiers (LXA-74) with what feeds them and what they
//! drive: Math, Math Multi, Expression, Logic, Switch and Random, wired to
//! each other as the file has them.
//!
//! Work starts at the channels that end a chain: each asks for its value,
//! and a modifier becomes a rig piece the first time something asks for
//! it. One that nothing in the scene ends up reading isn't made.
//!
//! Channel bundles have no piece. A switch of bundles becomes one Switch
//! for each channel in the bundle, and a camera's world position and
//! rotation in it one for each axis.
use super::Result;
use super::anim_import::target;
use super::phase1::{ChannelLink, RawItem, number, scene_kind, text};
use super::rig_import::{Maker, input, new_id, oid, substitute, wires};
use crate::animation::ChannelKey;
use crate::rig::{OUT, Piece, UNBOUND_MODIFIER_ITEM};
use std::collections::BTreeMap;

const BUNDLE: &str = "shChannelBundle";
const UNBUNDLE: &str = "shChannelUnbundle";
/// A Switch's or Math Multi's inputs, in order; a piece takes 16 inputs,
/// one of them a Switch's Index.
const PORTS: [&str; 15] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O",
];

/// The rig piece kind a file's modifier becomes.
fn piece_kind(modo: &str) -> Option<&'static str> {
    Some(match modo {
        "cmMathBasic" => "mod.math",
        "cmMathMulti" => "mod.mathMulti",
        "Expression" => "mod.expression",
        "cmLogic" => "mod.logic",
        "cmSwitch" | "cmGenericSwitch" => "mod.switch",
        "cmRandom" => "mod.random",
        _ => return None,
    })
}

/// Item types read here.
pub(super) fn handled(kind: &str) -> bool {
    piece_kind(kind).is_some() || kind == BUNDLE || kind == UNBUNDLE
}

/// Which number of a value that holds several is wanted.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Part {
    /// The channel of a bundle.
    lane: Option<String>,
    /// `pos.X` … `rot.Z` of a world matrix.
    axis: Option<String>,
}

/// Where a value comes from.
enum Source {
    Channel(ChannelKey),
    Constant(f64),
    /// From something that isn't imported.
    Missing,
}

/// The modifiers made so far.
#[derive(Default)]
struct Network {
    /// By file item, output and part; `None` while one is being made (a
    /// loop) and for one that can't be.
    made: BTreeMap<(u32, String, Part), Option<u64>>,
    /// The Math that takes 1 from a channel, by the channel's text.
    one_less: BTreeMap<String, u64>,
}

/// The parts of a world matrix channel; one empty part for any other.
fn parts(channel: &str) -> Vec<Part> {
    let Some(group) = matrix_group(channel) else {
        return vec![Part::default()];
    };
    let axis = |a| Part {
        lane: None,
        axis: Some(format!("{group}.{a}")),
    };
    ["X", "Y", "Z"].map(axis).into()
}

fn matrix_group(channel: &str) -> Option<&'static str> {
    match channel {
        "wposMatrix" => Some("pos"),
        "wrotMatrix" => Some("rot"),
        _ => None,
    }
}

/// Math's and Math Multi's operation.
fn math_op(m: &RawItem) -> Option<&'static str> {
    Some(match text(m, "operation").unwrap_or("add") {
        "add" => "add",
        "sub" => "subtract",
        "mul" => "multiply",
        "div" => "divide",
        "min" => "min",
        "max" => "max",
        _ => return None,
    })
}

fn logic_op(m: &RawItem) -> Option<&'static str> {
    let op = text(m, "operation").unwrap_or("equal");
    let all = crate::nodes::value_nodes::ops("logic");
    all.iter().map(|o| o.name).find(|o| *o == op)
}

/// Gives `p`'s input `port` its source; false when there is none.
fn wire(p: &mut Piece, port: &str, from: &Source) -> bool {
    match from {
        Source::Channel(k) => {
            p.names.insert(format!("in.{port}"), k.text());
            true
        }
        Source::Constant(v) => {
            crate::rig::fixed_input(p, port).is_some_and(|setting| p.set(setting, *v).is_ok())
        }
        Source::Missing => false,
    }
}

impl Maker<'_> {
    pub(super) fn modifiers(&mut self) -> Result<()> {
        let (items, extras) = (self.items, self.extras);
        let mut net = Network::default();
        for l in wires(extras) {
            let kind_of = |id: u32| items.get(&id).map_or("", |i| i.kind.as_str());
            if !handled(kind_of(l.from)) || kind_of(l.from) == BUNDLE {
                continue;
            }
            let to = kind_of(l.to);
            if to.is_empty() || to.starts_with("cm") || super::rig_import::handled(to) {
                continue;
            }
            for part in parts(&l.to_channel) {
                let Some(driven) = self.driven(l, &part) else {
                    self.leave("modifiers driving channels Operandi doesn't have".into());
                    continue;
                };
                match self.value(&mut net, l.from, &l.from_channel, &part)? {
                    Source::Channel(from) => self.drive(from, driven)?,
                    Source::Constant(_) | Source::Missing => {
                        self.leave("wires from nodes Operandi can't read".into());
                    }
                }
            }
        }
        for m in items.values().filter(|i| piece_kind(&i.kind).is_some()) {
            if !net.made.keys().any(|(id, _, _)| *id == m.id) {
                self.leave("modifiers that drive nothing".into());
            }
        }
        Ok(())
    }

    /// The channel `l` drives, ready to be driven: an item with a driven
    /// Visible has its eye turned on, since Default leaves the eye alone.
    fn driven(&mut self, l: &ChannelLink, part: &Part) -> Option<ChannelKey> {
        let kind = &self.items.get(&l.to)?.kind;
        let id = oid(l.to);
        if let Some(axis) = &part.axis {
            // World values go in as they are, so only where the world is
            // the item's own space.
            if !self.parents_stay_at_origin(id) {
                return None;
            }
            let item = self.scene.item_mut(id)?;
            if item.transform_stack.is_some() {
                return None;
            }
            // `world.rot` counts its angles in this order.
            let order = crate::scene::RotationOrder::Zyx;
            if axis.starts_with("rot.") {
                item.transform.set_rotation_order(order);
            }
            return Some(ChannelKey::new(id, axis));
        }
        if l.to_channel == "visible" && scene_kind(kind) {
            let item = self.scene.item_mut(id)?;
            (item.visible, item.hides_children) = (true, false);
            return Some(ChannelKey::new(id, "visible"));
        }
        let key = target(self.items, None, l.to, &l.to_channel)?;
        self.scene.item(key.item)?;
        Some(key)
    }

    /// Whether every item above `id` sits at the origin, unturned and
    /// unscaled, with nothing that moves it.
    fn parents_stay_at_origin(&self, id: u64) -> bool {
        let actions = &self.extras.actions;
        let moves = |i: u32| {
            wires(self.extras).any(|l| l.to == i)
                || [&actions.scene, &actions.edit]
                    .iter()
                    .filter_map(|layer| layer.records.get(&i))
                    .any(|r| r.values().any(|r| r.envelope.is_some()))
        };
        let mut above = self.scene.item(id).and_then(|i| i.parent);
        while let Some(parent) = above.and_then(|p| self.scene.item(p)) {
            let moved = self
                .items
                .values()
                .filter(|i| i.link("xfrmCore").is_some_and(|o| oid(o) == parent.id))
                .any(|i| moves(i.id));
            if moved
                || parent.transform_stack.is_some()
                || parent.transform.matrix() != glam::DMat4::IDENTITY
            {
                return false;
            }
            above = parent.parent;
        }
        true
    }

    /// Makes `from` drive `driven`: a modifier that drives nothing yet
    /// takes it itself, anything else gets a link.
    fn drive(&mut self, from: ChannelKey, driven: ChannelKey) -> Result<()> {
        let rig = &mut self.scene.animation.rig;
        if from.channel == OUT
            && let Some(p) = rig.piece_mut(from.item)
            && p.item == UNBOUND_MODIFIER_ITEM
        {
            p.item = driven.item;
            p.names.insert("driven".into(), driven.channel);
            return Ok(());
        }
        let mut p = Piece::new(new_id(self.scene)?, "link", driven.item, vec![from.item]);
        p.names.insert("driven".into(), driven.channel);
        p.names.insert("driver".into(), from.channel);
        p.names.insert("mode".into(), "direct".into());
        self.scene.animation.rig.pieces.push(p);
        self.count("channel links");
        Ok(())
    }

    /// What `m`'s input `channel` reads: what is wired in, or its own value.
    fn read_input(
        &mut self,
        net: &mut Network,
        m: &RawItem,
        channel: &str,
        part: &Part,
    ) -> Result<Source> {
        match input(self.extras, m.id, channel) {
            Some(l) => self.value(net, l.from, &l.from_channel, part),
            None if *part == Part::default() => {
                Ok(Source::Constant(number(m, channel).unwrap_or(0.)))
            }
            None => Ok(Source::Missing),
        }
    }

    /// The value of `from`'s channel, through bundles and modifiers.
    fn value(
        &mut self,
        net: &mut Network,
        from: u32,
        channel: &str,
        part: &Part,
    ) -> Result<Source> {
        let Some(item) = self.items.get(&from) else {
            return Ok(Source::Missing);
        };
        match (item.kind.as_str(), &part.lane) {
            (UNBUNDLE, None) => {
                let lane = Part {
                    lane: Some(channel.to_owned()),
                    axis: part.axis.clone(),
                };
                self.read_input(net, item, "In", &lane)
            }
            (BUNDLE, Some(lane)) => {
                let inner = Part {
                    lane: None,
                    axis: part.axis.clone(),
                };
                self.read_input(net, item, lane, &inner)
            }
            (kind, _) if piece_kind(kind).is_some() => {
                let made = self.modifier(net, item, channel, part)?;
                Ok(made.map_or(Source::Missing, |id| {
                    Source::Channel(ChannelKey::new(id, OUT))
                }))
            }
            (kind, None) => {
                let key = match &part.axis {
                    Some(axis) => (scene_kind(kind)
                        && matrix_group(channel).is_some_and(|g| axis.starts_with(g)))
                    .then(|| ChannelKey::new(oid(from), &format!("world.{axis}"))),
                    None => target(self.items, None, from, channel),
                };
                Ok(key
                    .filter(|k| self.scene.item(k.item).is_some())
                    .map_or(Source::Missing, Source::Channel))
            }
            _ => Ok(Source::Missing),
        }
    }

    /// The piece for `m`'s output `channel`, made when it's first asked
    /// for; `None` when it can't be made or reads itself.
    fn modifier(
        &mut self,
        net: &mut Network,
        m: &RawItem,
        channel: &str,
        part: &Part,
    ) -> Result<Option<u64>> {
        let key = (m.id, channel.to_owned(), part.clone());
        if let Some(made) = net.made.get(&key) {
            return Ok(*made);
        }
        net.made.insert(key.clone(), None);
        let kind = piece_kind(&m.kind).expect("a modifier");
        // Only a switch passes on a bundle or a matrix.
        if kind != "mod.switch" && *part != Part::default() {
            return Ok(None);
        }
        let mut p = Piece::new(0, kind, UNBOUND_MODIFIER_ITEM, Vec::new());
        let whole = match kind {
            "mod.math" => match math_op(m) {
                Some(op) => {
                    p.names.insert("op".into(), op.into());
                    self.wire_all(net, m, &mut p, &[("A", "input1"), ("B", "input2")])?
                }
                None => false,
            },
            "mod.mathMulti" => match math_op(m) {
                Some(op) => {
                    p.names.insert("op".into(), op.into());
                    self.wire_list(net, m, &mut p, part)?
                }
                None => false,
            },
            "mod.expression" => self.expression(net, m, &mut p)?,
            "mod.logic" => self.logic(net, m, channel, &mut p)?,
            "mod.switch" => {
                self.wire_list(net, m, &mut p, part)? && self.wire_index(net, m, &mut p)?
            }
            _ => {
                let ports = [("Seed", "seed"), ("Min", "min"), ("Max", "max")];
                self.wire_all(net, m, &mut p, &ports)?
            }
        };
        if !whole {
            self.leave(format!(
                "{} nodes with an operation or input Operandi can't read",
                crate::rig_list::name(&p)
            ));
            return Ok(None);
        }
        let _ = p.set("enable", number(m, "enable").unwrap_or(1.));
        p.id = new_id(self.scene)?;
        let id = p.id;
        self.scene.animation.rig.pieces.push(p);
        self.map.entry(m.id).or_insert((id, kind));
        self.count("modifiers");
        net.made.insert(key, Some(id));
        Ok(Some(id))
    }

    /// Wires each (port, file channel); false when one can't be read.
    fn wire_all(
        &mut self,
        net: &mut Network,
        m: &RawItem,
        p: &mut Piece,
        ports: &[(&str, &str)],
    ) -> Result<bool> {
        for (port, channel) in ports {
            let from = self.read_input(net, m, channel, &Part::default())?;
            if !wire(p, port, &from) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Wires everything linked to `m`'s `inputs`, in the file's order.
    fn wire_list(
        &mut self,
        net: &mut Network,
        m: &RawItem,
        p: &mut Piece,
        part: &Part,
    ) -> Result<bool> {
        let extras = self.extras;
        let mut links: Vec<&ChannelLink> = wires(extras)
            .filter(|l| l.to == m.id && l.to_channel == "inputs")
            .collect();
        links.sort_by_key(|l| l.input_order);
        if links.is_empty() || links.len() > PORTS.len() {
            return Ok(false);
        }
        for (port, l) in PORTS.iter().zip(links) {
            let from = self.value(net, l.from, &l.from_channel, part)?;
            if !wire(p, port, &from) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// A Switch's Index. The file counts its inputs from 1, Operandi from
    /// 0 (provisional, LXL-Q01), so a wired one goes through a Math that
    /// takes 1 away.
    fn wire_index(&mut self, net: &mut Network, m: &RawItem, p: &mut Piece) -> Result<bool> {
        let index = match self.read_input(net, m, "switch", &Part::default())? {
            Source::Constant(v) => Source::Constant(v - 1.),
            Source::Missing => Source::Missing,
            Source::Channel(k) => {
                let text = k.text();
                let id = match net.one_less.get(&text) {
                    Some(id) => *id,
                    None => {
                        let id = new_id(self.scene)?;
                        let mut less = Piece::new(id, "mod.math", UNBOUND_MODIFIER_ITEM, vec![]);
                        less.names.insert("op".into(), "subtract".into());
                        less.names.insert("in.A".into(), text.clone());
                        let _ = less.set("b", 1.);
                        self.scene.animation.rig.pieces.push(less);
                        net.one_less.insert(text, id);
                        id
                    }
                };
                Source::Channel(ChannelKey::new(id, OUT))
            }
        };
        Ok(wire(p, "Index", &index))
    }

    /// An Expression: constants become numbers in the text.
    fn expression(&mut self, net: &mut Network, m: &RawItem, p: &mut Piece) -> Result<bool> {
        let mut constants: BTreeMap<&str, f64> = BTreeMap::new();
        for (port, channel) in [
            ("A", "inputA"),
            ("B", "inputB"),
            ("C", "inputC"),
            ("D", "inputD"),
        ] {
            match self.read_input(net, m, channel, &Part::default())? {
                Source::Constant(v) => {
                    constants.insert(port, v);
                }
                Source::Missing => return Ok(false),
                wired @ Source::Channel(_) => {
                    wire(p, port, &wired);
                }
            }
        }
        let expr = substitute(text(m, "expression").unwrap_or_default(), &constants);
        if crate::rig_expression::Expr::parse(&expr).is_err() {
            return Ok(false);
        }
        p.names.insert("expr".into(), expr);
        Ok(true)
    }

    /// Logic: `output` gives the two values it's set to (its own, or one
    /// of its inputs passed on), `result` 1 or 0.
    fn logic(
        &mut self,
        net: &mut Network,
        m: &RawItem,
        channel: &str,
        p: &mut Piece,
    ) -> Result<bool> {
        let Some(op) = logic_op(m) else {
            return Ok(false);
        };
        p.names.insert("op".into(), op.into());
        if !self.wire_all(net, m, p, &[("A", "input1"), ("B", "input2")])? {
            return Ok(false);
        }
        if channel == "result" {
            return Ok(true);
        }
        for (port, option, own) in [
            ("True", "optionTrue", "valueTrue"),
            ("False", "optionFalse", "valueFalse"),
        ] {
            let from = match text(m, option) {
                None => own,
                Some("outputTrue") => "valueTrue",
                Some("outputFalse") => "valueFalse",
                Some("outputA") => "input1",
                Some("outputB") => "input2",
                Some(_) => return Ok(false),
            };
            if !self.wire_all(net, m, p, &[(port, from)])? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
