//! Simulation values: named numbers on every element a solver steps
//! (particles, material points, ...). Solvers read a short list of fixed
//! names ([`STICK`], [`SLEEP`], [`REMOVE`]); any other name is the user's
//! own and travels with its element untouched. An element without a
//! channel has the name's default ([`default_of`]).
//!
//! The names are Operandi's own and *provisional* (PHYS-Q29).

use serde::{Deserialize, Serialize};

/// 0 to 1: how much an element holds on to what it touches. At 1 (or
/// more) a particle stays where it hit a body and rides it; below, the
/// sliding and bouncing are cut by that share.
pub const STICK: &str = "stick";
/// Above 0.5 an element isn't moved: it keeps its place, and its speed is
/// zero. Others still meet it.
pub const SLEEP: &str = "sleep";
/// Above 0.5 an element is taken out at the end of the step it was set in.
pub const REMOVE: &str = "remove";

/// Names the solvers write; set from outside they are overwritten.
/// `stuck`: 1 + the index of the collider a stuck particle rides, 0 when
/// free. `stuckX`, `stuckY`, `stuckZ`: where on that collider, in its own
/// frame.
pub const STUCK: &str = "stuck";
pub const STUCK_AT: [&str; 3] = ["stuckX", "stuckY", "stuckZ"];

/// The value an element without the channel has.
pub fn default_of(_name: &str) -> f32 {
    0.0
}

/// One named number per element, in element order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub name: String,
    pub data: Vec<f32>,
}

/// The values of one list of elements (a particle system, a material
/// body, ...): channels in the order they were made, each as long as the
/// list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Values {
    pub channels: Vec<Channel>,
}

impl Values {
    pub fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }

    /// The channel `name`, if any element has it.
    pub fn get(&self, name: &str) -> Option<&[f32]> {
        (self.channels.iter())
            .find(|c| c.name == name)
            .map(|c| c.data.as_slice())
    }

    /// Element `i`'s value of `name`, or the default.
    pub fn value(&self, name: &str, i: usize) -> f32 {
        self.get(name)
            .and_then(|d| d.get(i).copied())
            .unwrap_or_else(|| default_of(name))
    }

    /// The channel `name` for `len` elements, made with the default when
    /// it isn't there yet.
    pub fn channel_mut(&mut self, name: &str, len: usize) -> &mut Vec<f32> {
        let at = match self.channels.iter().position(|c| c.name == name) {
            Some(at) => at,
            None => {
                self.channels.push(Channel {
                    name: name.to_string(),
                    data: vec![default_of(name); len],
                });
                self.channels.len() - 1
            }
        };
        &mut self.channels[at].data
    }

    /// Sets element `i`'s `name` (of `len` elements).
    pub fn set(&mut self, name: &str, i: usize, len: usize, v: f32) {
        self.channel_mut(name, len)[i] = v;
    }

    /// Adds one element at the end with these values; channels it doesn't
    /// name get their default, names no element had yet get a channel.
    /// `len` is how many elements there were before.
    pub fn push(&mut self, len: usize, given: &[(String, f32)]) {
        for (name, _) in given {
            self.channel_mut(name, len);
        }
        for c in &mut self.channels {
            let v = (given.iter())
                .find(|(name, _)| *name == c.name)
                .map_or_else(|| default_of(&c.name), |g| g.1);
            c.data.push(v);
        }
    }

    /// Keeps the elements `keep` says yes to, in order.
    pub fn retain(&mut self, keep: &[bool]) {
        for c in &mut self.channels {
            let mut i = 0;
            c.data.retain(|_| {
                i += 1;
                keep[i - 1]
            });
        }
    }

    /// Whether every channel has `len` entries and a name of its own.
    pub fn is_consistent(&self, len: usize) -> bool {
        let lengths = self.channels.iter().all(|c| c.data.len() == len);
        let names = (self.channels.iter().enumerate())
            .all(|(n, c)| !self.channels[..n].iter().any(|d| d.name == c.name));
        lengths && names
    }
}

/// Refuses values given to every element of `what` with a bad name, a
/// name given twice or a number that isn't finite.
pub(crate) fn validate_given(given: &[(String, f32)], what: &str) -> crate::error::Result<()> {
    let bad = (given.iter().enumerate()).find(|(n, (name, v))| {
        !valid_name(name) || !v.is_finite() || given[..*n].iter().any(|o| o.0 == *name)
    });
    match bad {
        Some((_, (name, _))) => Err(crate::error::PhysicsError::InvalidSetup(format!(
            "{what}: value {name:?} needs a name of letters, digits and _ (given once, not stuck or stuckX/Y/Z) and a finite number"
        ))),
        None => Ok(()),
    }
}

/// Whether `name` may be given to elements: not empty, not one the
/// solvers write, letters, digits and `_` only.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name != STUCK
        && !STUCK_AT.contains(&name)
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
