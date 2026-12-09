//! An editable, shape-preserving cubic ramp for Falloff Shape (#28).
use crate::{Falloff, FalloffShape};
use serde::{Deserialize, Serialize};

/// The inline editor is for short ramps. Inline storage keeps falloff
/// descriptors Copy and avoids allocation in per-point evaluation.
pub const MAX_CURVE_KEYS: usize = 8;
/// Separate keys by at least one part in 1024 so edits remain well
/// conditioned, including after rounding to stored precision.
pub const MIN_CURVE_KEY_GAP: f32 = 1. / 1024.;
const CURVE_VERSION: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FalloffCurve {
    keys: [[f32; 2]; MAX_CURVE_KEYS],
    slopes: [f32; MAX_CURVE_KEYS],
    len: u8,
}

impl Default for FalloffCurve {
    fn default() -> Self {
        Self::LINEAR
    }
}

impl FalloffCurve {
    pub const LINEAR: Self = Self {
        keys: [
            [0., 1.],
            [1., 0.],
            [0.; 2],
            [0.; 2],
            [0.; 2],
            [0.; 2],
            [0.; 2],
            [0.; 2],
        ],
        slopes: [-1., -1., 0., 0., 0., 0., 0., 0.],
        len: 2,
    };

    /// Keys are [position, weight], with fixed positions 0 and 1 at the ends.
    pub fn new(keys: &[[f32; 2]]) -> crate::Result<Self> {
        let len = keys.len();
        if !(2..=MAX_CURVE_KEYS).contains(&len) {
            return Err(format!("Falloff Curve needs 2 to {MAX_CURVE_KEYS} keys"));
        }
        if keys[0][0] != 0.
            || keys[len - 1][0] != 1.
            || keys.iter().flatten().any(|x| !(0. ..=1.).contains(x))
            || keys
                .windows(2)
                .any(|p| p[1][0] - p[0][0] < MIN_CURVE_KEY_GAP)
        {
            return Err("Falloff Curve keys must be ordered and separated, with positions 0 and 1 at the ends and weights from 0 to 1".into());
        }

        let mut curve = Self {
            keys: [[0.; 2]; MAX_CURVE_KEYS],
            slopes: [0.; MAX_CURVE_KEYS],
            len: len as u8,
        };
        curve.keys[..len].copy_from_slice(keys);
        let secant = |i: usize| (keys[i + 1][1] - keys[i][1]) / (keys[i + 1][0] - keys[i][0]);
        curve.slopes[0] = secant(0);
        curve.slopes[len - 1] = secant(len - 2);
        for i in 1..len - 1 {
            let (left, right) = (secant(i - 1), secant(i));
            // The harmonic mean gives an interior slope at most twice the
            // shallower secant. At a flat or turning key the tangent is flat.
            if left * right > 0. {
                curve.slopes[i] = 2. * left * right / (left + right);
            }
        }
        Ok(curve)
    }

    pub fn keys(&self) -> &[[f32; 2]] {
        &self.keys[..self.len as usize]
    }

    pub fn weight(&self, t: f64) -> f64 {
        let t = t.clamp(0., 1.);
        if t.is_nan() {
            return t;
        }
        let keys = self.keys();
        if keys.len() == 2 {
            let a = f64::from(keys[0][1]);
            let b = f64::from(keys[1][1]);
            return a * (1. - t) + b * t;
        }
        let i = keys.partition_point(|k| f64::from(k[0]) < t).max(1) - 1;
        let [a, y0] = keys[i].map(f64::from);
        let [b, y1] = keys[i + 1].map(f64::from);
        let span = b - a;
        let u = (t - a) / span;
        let v = 1. - u;
        // Cubic Hermite basis using the pair of baked slopes.
        let weight = v * v * ((1. + 2. * u) * y0 + u * span * f64::from(self.slopes[i]))
            + u * u * ((1. + 2. * v) * y1 - v * span * f64::from(self.slopes[i + 1]));
        weight.clamp(y0.min(y1), y0.max(y1))
    }
}

/// Only Curve writes this payload. The legacy shape variants retain their
/// serde representation, and the derived slopes are rebuilt on read.
#[derive(Serialize, Deserialize)]
struct SavedCurve<K> {
    version: u8,
    keys: K,
}

impl Serialize for FalloffCurve {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        SavedCurve {
            version: CURVE_VERSION,
            keys: self.keys(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for FalloffCurve {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let saved = SavedCurve::<Vec<[f32; 2]>>::deserialize(deserializer)?;
        if saved.version != CURVE_VERSION {
            return Err(serde::de::Error::custom(
                "Unsupported Falloff Curve version",
            ));
        }
        Self::new(&saved.keys).map_err(serde::de::Error::custom)
    }
}

impl Falloff {
    pub(crate) fn has_curve(&self) -> bool {
        matches!(self.shape(), Some(FalloffShape::Curve(_)))
    }

    /// The adjustable Shape field, where this falloff type has one.
    pub fn shape(&self) -> Option<FalloffShape> {
        let mut field = *self;
        field.shape_mut().map(|s| *s)
    }

    pub fn shape_mut(&mut self) -> Option<&mut FalloffShape> {
        Some(match self {
            Self::Linear(f) => &mut f.shape,
            Self::Radial(f) => &mut f.shape,
            Self::Cylinder(f) => &mut f.shape,
            Self::Selection(f) => &mut f.shape,
            Self::SoftSelection(f) => &mut f.shape,
            Self::Coplanar(f) => &mut f.shape,
            Self::Element(f) => &mut f.shape,
            _ => return None,
        })
    }
}
