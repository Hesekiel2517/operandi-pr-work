//! Rest positions for textures that stay on simulated material (FLIP
//! liquid, and later material points), after Neyret 2003, "Advected
//! Textures".
//!
//! A texture looked up at a particle's starting position (its rest
//! position) moves with the material, but stretches without end as the
//! material deforms. So each particle keeps several rest layers. Each
//! layer adds up how much the material around the particle has been
//! deformed since that layer was last anchored (the strain rate, the
//! symmetric part of the velocity gradient, times time). When a layer's
//! distortion reaches `max_distortion` it is anchored again where the
//! particle is now. The layers start a fraction of the limit apart, so
//! they are never all re-anchored together, and a shader blends them with
//! [`rest_weight`]: a layer weighs nothing when it is re-anchored and
//! when it is about to be, so the jump never shows.
//!
//! Translation and turning are not distortion, so material that only
//! moves or spins keeps its texture for good. Everything here is per
//! particle and in a fixed order: the same input gives the same bits.

use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::setup::Vec3;

/// The most rest layers a domain may ask for.
pub const MAX_REST_LAYERS: u32 = 4;

/// Rest layers for a domain's particles.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RestLayers {
    /// 1 to [`MAX_REST_LAYERS`]; 2 or 3 is usual. With one layer the
    /// texture jumps where it is re-anchored.
    pub layers: u32,
    /// How much distortion (strain, unitless: 1 is the material stretched
    /// to about twice its size) a layer takes before it is re-anchored.
    pub max_distortion: f32,
}

impl Default for RestLayers {
    /// Three layers, re-anchored at a distortion of 1.
    fn default() -> RestLayers {
        RestLayers {
            layers: 3,
            max_distortion: 1.0,
        }
    }
}

impl RestLayers {
    /// Where layer `layer` starts: the layers are spread evenly over the
    /// limit, layer 0 just anchored.
    pub(crate) fn start_distortion(&self, layer: u32) -> f32 {
        self.max_distortion * layer as f32 / self.layers.max(1) as f32
    }

    pub(crate) fn validate(&self, owner: &str) -> Result<()> {
        if self.layers == 0 || self.layers > MAX_REST_LAYERS {
            return Err(PhysicsError::InvalidSetup(format!(
                "{owner}: rest layers are 1 to {MAX_REST_LAYERS}"
            )));
        }
        if !(self.max_distortion > 0.0 && self.max_distortion.is_finite()) {
            return Err(PhysicsError::InvalidSetup(format!(
                "{owner}: the rest layers' distortion limit must be above 0"
            )));
        }
        Ok(())
    }
}

/// How much a layer at `distortion` counts in the blend, before the
/// layers' weights are scaled to add up to 1: 0 when just anchored, 1
/// halfway to the limit, 0 again at it. With one layer it is always 1.
pub fn rest_weight(distortion: f32, settings: &RestLayers) -> f32 {
    if settings.layers <= 1 {
        return 1.0;
    }
    let x = (distortion / settings.max_distortion).clamp(0.0, 1.0);
    1.0 - (2.0 * x - 1.0).abs()
}

/// The strain rate of a velocity gradient (row-major, 1/s): the size
/// (Frobenius norm) of its symmetric part. Turning has none.
pub(crate) fn strain_rate(c: &[f32; 9]) -> f32 {
    let mut sum = 0.0f32;
    for a in 0..3 {
        for b in 0..3 {
            let s = 0.5 * (c[3 * a + b] + c[3 * b + a]);
            sum += s * s;
        }
    }
    sum.sqrt()
}

/// A new particle's layers: every one anchored at `position`, spread over
/// the limit.
pub(crate) fn start(
    settings: &RestLayers,
    position: Vec3,
    rest: &mut Vec<Vec3>,
    distortion: &mut Vec<f32>,
) {
    for layer in 0..settings.layers {
        rest.push(position);
        distortion.push(settings.start_distortion(layer));
    }
}

/// One step of `h` seconds for one particle's layers, now at `position`
/// with velocity gradient `c`: each layer gathers the strain, and one
/// that reaches the limit is anchored again at `position`.
pub(crate) fn advance(
    settings: &RestLayers,
    rest: &mut [Vec3],
    distortion: &mut [f32],
    position: Vec3,
    c: &[f32; 9],
    h: f32,
) {
    let gained = strain_rate(c) * h;
    let max = settings.max_distortion;
    for (r, d) in rest.iter_mut().zip(distortion.iter_mut()) {
        let reached = *d + gained;
        if reached >= max {
            *r = position;
        }
        // Every layer gains the same, so wrapping keeps them as far apart
        // as they started. A step that stretches past the whole limit
        // re-anchors every layer at once: then the texture jumps.
        *d = reached.rem_euclid(max);
    }
}
