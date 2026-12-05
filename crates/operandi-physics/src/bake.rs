//! Bake to keys: thin a per-frame motion down to the keys that matter.
//! A cube that falls, bounces and rests needs a handful of keys instead of
//! one per frame, and the curves stay editable.
//!
//! A frame is kept only where dropping it would move some channel further
//! than its tolerance from the straight line between the kept neighbours.
//! Keys on all channels of a body land on the same frames. Core writes the
//! keys with linear slopes, so the curve between them is that straight line.
//!
//! Ported from aisPhysics (`keythin.py`, simplify) under the MIT licence;
//! its copyright and permission notice is in LICENSES/MIT-aisPhysics.txt.

use serde::{Deserialize, Serialize};

use crate::setup::{BodyId, Pose};
use crate::simulation::Simulation;

/// One key.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub frame: i32,
    pub value: f32,
}

/// The thinned keys of one channel of one body. `channel` is the index of
/// the channel as core passed it (core decides what x, y, z and rotation
/// channels it bakes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BakedKeys {
    pub body: BodyId,
    pub channel: usize,
    pub keys: Vec<Key>,
}

/// The indices of the frames to key, always including the first and last.
/// `channels[c][i]` is channel `c` at `frames[i]`; frames rise.
/// Channels and tolerances pair up; a missing tolerance counts as zero.
pub fn thin_keys(frames: &[i32], channels: &[Vec<f32>], tolerances: &[f32]) -> Vec<usize> {
    let n = frames.len();
    // Too few frames to drop any, or channels that don't fit: key them all.
    if n <= 2 || channels.iter().any(|c| c.len() != n) {
        return (0..n).collect();
    }
    let mut kept = vec![0];
    let mut anchor = 0;
    for end in 2..n {
        let span = (frames[end] - frames[anchor]) as f32;
        if span <= 0.0 {
            continue;
        }
        let strays = (anchor + 1..end).any(|i| {
            let t = (frames[i] - frames[anchor]) as f32 / span;
            channels.iter().enumerate().any(|(c, values)| {
                let line = values[anchor] + t * (values[end] - values[anchor]);
                (line - values[i]).abs() > tolerances.get(c).copied().unwrap_or(0.0)
            })
        });
        if strays {
            kept.push(end - 1);
            anchor = end - 1;
        }
    }
    kept.push(n - 1);
    kept
}

/// [`thin_keys`], returned as keys per channel of `body`.
pub fn bake_keys(
    body: BodyId,
    frames: &[i32],
    channels: &[Vec<f32>],
    tolerances: &[f32],
) -> Vec<BakedKeys> {
    let kept = thin_keys(frames, channels, tolerances);
    channels
        .iter()
        .enumerate()
        .map(|(channel, values)| BakedKeys {
            body,
            channel,
            keys: kept
                .iter()
                .map(|&i| Key {
                    frame: frames[i],
                    value: values[i],
                })
                .collect(),
        })
        .collect()
}

impl Simulation {
    /// One body's pose at every cached frame of the range (valid or stale),
    /// for core to turn into its own channels before baking.
    pub fn body_track(&self, body: BodyId) -> (Vec<i32>, Vec<Pose>) {
        let s = &self.setup().settings;
        (s.frame_start..=s.frame_end)
            .filter_map(|f| Some((f, self.frame(f)?.state.body(body)?.pose)))
            .unzip()
    }
}
