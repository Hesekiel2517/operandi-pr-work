//! Start, End and Slide for the path tools (EC-21): only a stretch of the
//! path is used. Start and End are fractions of the path's **length**
//! (0 = its first point, 1 = its last) and Slide moves both along it.
//!
//! Provisional reading (docs/SPECIFICATION_QUESTIONS.md, EC-Q6), matching
//! Curve Slice's Start / End / Slide (MOQ-64): the stretch runs from
//! Start + Slide to End + Slide, each held to 0..1, so sliding past an end
//! shortens it rather than wrapping round, closed paths included. A
//! stretch of a closed path is an open run: it doesn't join back to its
//! start. The Steps fill the stretch as they would fill the whole path.
//! The full stretch (0, 1, 0) gives exactly the path as before.
use super::{Section, by_length, unit_or};
use crate::Result;
use crate::curves::CurveKind;
use glam::DVec3;

/// Below this (as a fraction of the path's length) the stretch has no
/// length to follow: well under one of 10 000 steps.
const NO_STRETCH: f64 = 1e-9;

/// The stretch of the path the tool follows (EC-21).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathStretch {
    /// Fraction of the path's length where the stretch starts.
    pub start: f64,
    /// Fraction of the path's length where it ends.
    pub end: f64,
    /// Added to Start and End.
    pub slide: f64,
}
impl Default for PathStretch {
    /// The whole path (the live op's observed defaults, EC-21).
    fn default() -> Self {
        Self {
            start: 0.,
            end: 1.,
            slide: 0.,
        }
    }
}
impl PathStretch {
    /// The stretch as (from, to) length fractions, or `None` for the
    /// whole path. An error when the values aren't numbers or leave
    /// nothing of the path.
    pub fn limits(&self) -> Result<Option<(f64, f64)>> {
        if !(self.start.is_finite() && self.end.is_finite() && self.slide.is_finite()) {
            return Err("Start, End and Slide must be numbers".into());
        }
        let a = (self.start + self.slide).clamp(0., 1.);
        let b = (self.end + self.slide).clamp(0., 1.);
        if b - a < NO_STRETCH {
            return Err(
                "Start, End and Slide leave none of the path: End must be past Start".into(),
            );
        }
        Ok((a > 0. || b < 1.).then_some((a, b)))
    }
}

/// The curve parameters of a smooth path's sections in the stretch
/// (`a`, `b`): `fractions` (0..1) spread over it evenly by length with
/// By Length, else evenly by parameter between its ends.
pub(super) fn params(
    points: &[DVec3],
    kind: CurveKind,
    closed: bool,
    spans: usize,
    even_length: bool,
    (a, b): (f64, f64),
    fractions: &[f64],
) -> Vec<f64> {
    if even_length {
        let wanted: Vec<f64> = fractions.iter().map(|f| a + f * (b - a)).collect();
        return by_length(points, kind, closed, spans, &wanted);
    }
    let (ua, ub) = ends(points, kind, closed, spans, (a, b));
    fractions.iter().map(|f| ua + f * (ub - ua)).collect()
}

/// Automatic Steps in the stretch: the stretch's ends plus every
/// automatic step strictly between them.
pub(super) fn automatic(
    points: &[DVec3],
    kind: CurveKind,
    closed: bool,
    spans: usize,
    stretch: (f64, f64),
    steps: &[f64],
) -> Vec<f64> {
    let (ua, ub) = ends(points, kind, closed, spans, stretch);
    let mut out = vec![ua];
    out.extend(steps.iter().copied().filter(|&u| u > ua && u < ub));
    out.push(ub);
    out
}

/// The curve parameters at the stretch's two ends.
fn ends(
    points: &[DVec3],
    kind: CurveKind,
    closed: bool,
    spans: usize,
    (a, b): (f64, f64),
) -> (f64, f64) {
    let u = by_length(points, kind, closed, spans, &[a, b]);
    (u[0], u[1])
}

/// Pen sections in the stretch: one where it starts, one on each point
/// strictly inside it and one where it ends. The ends face along their
/// segment; a point inside faces the average of its two (CX-22).
pub(super) fn pen_sections(
    points: &[DVec3],
    closed: bool,
    (a, b): (f64, f64),
) -> Result<Vec<Section>> {
    // The polyline's corners in order, the first again at the end when
    // closed, and the length run up to each.
    let mut run: Vec<DVec3> = points.to_vec();
    if closed && let Some(&first) = points.first() {
        run.push(first);
    }
    let mut lengths = vec![0.];
    for w in run.windows(2) {
        lengths.push(lengths.last().copied().unwrap_or(0.) + w[0].distance(w[1]));
    }
    let total = lengths.last().copied().unwrap_or(0.);
    if run.len() < 2 || !total.is_finite() || total <= 0. {
        return Err("The path has no length".into());
    }
    let segments = run.len() - 1;
    let seg = |i: usize| unit_or(run[i + 1] - run[i], DVec3::Y);
    // The point `along` metres in, and the segment it lies on.
    let at = |along: f64| {
        let i = lengths
            .partition_point(|&l| l <= along)
            .saturating_sub(1)
            .min(segments - 1);
        let span = lengths[i + 1] - lengths[i];
        let t = if span > 0. {
            (along - lengths[i]) / span
        } else {
            0.
        };
        Section {
            position: run[i].lerp(run[i + 1], t.clamp(0., 1.)),
            tangent: seg(i),
        }
    };
    let (la, lb) = (a * total, b * total);
    let gap = NO_STRETCH * total;
    let mut out = vec![at(la)];
    for i in 1..segments {
        if lengths[i] > la + gap && lengths[i] < lb - gap {
            out.push(Section {
                position: run[i],
                tangent: unit_or(seg(i - 1) + seg(i), seg(i)),
            });
        }
    }
    out.push(at(lb));
    Ok(out)
}
