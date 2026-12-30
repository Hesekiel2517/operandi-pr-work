//! Bridge under a falloff (FET-10, FET-40..46, falloff-every-tool-2026-12-29).
//!
//! A joined pair of points has two weights, read at the outlines' own points.
//! A ring `t` of the way along sits at `t wA / (t wA + (1 - t) wB)` instead,
//! on the line or curve the bridge has without the falloff, so rings crowd
//! towards the lower weight. Only the ratio counts; the pairing stays.
//!
//! Ours (FET-46): where one end weighs 0 every ring lands on it. The
//! reference leaves polygons without area there; here the rings are that end's
//! own point and polygons with fewer than three corners are left out.

/// Closer to an outline than this fraction, a ring is on it.
const ON_OUTLINE: f64 = 1e-9;

/// Where the ring `t` of the way from `ends.0` to `ends.1` sits: exactly 0
/// or 1 when it is one of the ends itself.
pub(crate) fn ring_fraction(t: f64, ends: (u32, u32), weights: Option<&[f64]>) -> f64 {
    let Some(weights) = weights else {
        return t;
    };
    let at = |v: u32| weights.get(v as usize).copied().unwrap_or(1.).max(0.);
    let (from, to) = (t * at(ends.0), (1. - t) * at(ends.1));
    if from + to <= 0. {
        return t;
    }
    let moved = from / (from + to);
    if moved < ON_OUTLINE {
        0.
    } else if moved > 1. - ON_OUTLINE {
        1.
    } else {
        moved
    }
}
