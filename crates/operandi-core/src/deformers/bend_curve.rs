//! Bend++'s curve when its rings bend by different amounts (Jason,
//! 2026-12-30): each ring's Bend is a share of Strength, blended in between
//! as Size is, so 0 % is straight there and 100 % as tight as without rings.
//! With every ring at 100 % the curve is a circle and `bend_box.rs` works
//! it out directly.
use crate::deformers::bend_rings::{BendRings, bend_blend};

/// Pieces along the box, besides a cut at each ring. Every piece is an arc
/// that turns exactly as far as the blend says.
const PIECES: usize = 128;

/// Where the curve is and which way it runs, against its start: metres
/// along the Axis, metres toward the lean, radians from the Axis.
#[derive(Clone, Copy, Default)]
struct Pose {
    up: f64,
    lean: f64,
    turn: f64,
}
impl Pose {
    /// `length` metres on along an arc that turns `bend` radians a metre.
    fn on(self, length: f64, bend: f64) -> Self {
        let half = length * bend / 2.;
        let chord = if half == 0. {
            length
        } else {
            length * half.sin() / half
        };
        let (sin, cos) = (self.turn + half).sin_cos();
        Self {
            up: self.up + chord * cos,
            lean: self.lean + chord * sin,
            turn: self.turn + length * bend,
        }
    }
}

pub(super) struct BendCurve {
    /// Shares of the box's length, 0 to 1, and the curve there.
    at: Vec<f64>,
    pose: Vec<Pose>,
    /// Radians per metre from each to the next.
    bend: Vec<f64>,
    /// Radians per metre past the bottom and past the top.
    past: [f64; 2],
    length: f64,
}
impl BendCurve {
    /// `bend_per_metre` is the bend at 100 %, `start` the share where the
    /// curve starts straight. With `halves_oppose` the part below the start
    /// leans the other way; with `goes_on` the bend carries on past the box.
    pub fn new(
        rings: &BendRings,
        length: f64,
        bend_per_metre: f64,
        start: f64,
        halves_oppose: bool,
        goes_on: bool,
    ) -> Self {
        let share = bend_blend(rings);
        let leans = |at: f64| if halves_oppose && at < start { -1. } else { 1. };
        let mut at: Vec<f64> = (0..=PIECES).map(|i| i as f64 / PIECES as f64).collect();
        at.extend(rings.list.iter().map(|r| r.at));
        at.sort_by(f64::total_cmp);
        at.dedup();
        let bend: Vec<f64> = at
            .windows(2)
            .map(|w| {
                // Simpson's rule: exact, the blend is a cubic in a piece.
                let middle = (w[0] + w[1]) / 2.;
                let mean = (share(w[0]) + 4. * share(middle) + share(w[1])) / 6.;
                mean * bend_per_metre * leans(middle)
            })
            .collect();
        let step = |i: usize| (at[i + 1] - at[i]) * length;
        // The start is one of the places: an end or the middle.
        let first = at.partition_point(|&a| a < start);
        let turned: f64 = (0..first).map(|i| step(i) * bend[i]).sum();
        let mut pose = vec![Pose {
            turn: -turned,
            ..Pose::default()
        }];
        for (i, &bend) in bend.iter().enumerate() {
            pose.push(pose[i].on(step(i), bend));
        }
        let from = pose[first];
        for p in &mut pose {
            p.up -= from.up;
            p.lean -= from.lean;
        }
        pose[first] = Pose::default();
        let end = |at: f64| {
            if goes_on {
                share(at) * bend_per_metre * leans(at)
            } else {
                0.
            }
        };
        let past = [end(0.), end(1.)];
        Self {
            at,
            pose,
            bend,
            past,
            length,
        }
    }

    /// Where a point level with `share` and `side` metres toward the lean
    /// goes: metres up the Axis and toward the lean, from the start.
    pub fn place(&self, share: f64, side: f64) -> (f64, f64) {
        let last = self.at.len() - 1;
        let (from, bend) = if share < 0. {
            (0, self.past[0])
        } else if share > 1. {
            (last, self.past[1])
        } else {
            let i = self.at.partition_point(|&a| a <= share).clamp(1, last) - 1;
            (i, self.bend[i])
        };
        let on = self.pose[from].on((share - self.at[from]) * self.length, bend);
        let (sin, cos) = on.turn.sin_cos();
        (on.up - side * sin, on.lean + side * cos)
    }
}
