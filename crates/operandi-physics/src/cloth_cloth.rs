//! Two cloths meet (`ClothDesc::meets_cloths` on both): a sheet dropped on
//! another lies on it and weighs it down, a flag can't pass through a
//! curtain.
//!
//! Each cloth meets the others where the frame before left them, held
//! still (`flip_cloth.rs`'s walls). A point whose move goes through one
//! of their triangles stops on its side, and a point closer to one than
//! twice its cloth's Thickness goes out to that, with Coulomb friction
//! along it. What that took from the point's momentum goes to the other
//! cloth's points, which take it in the next frame as a plain impulse
//! (`cloth_grains.rs`; laden as sand is, a fast hit barely moved the
//! other cloth): the cloths step one after the other, so a cloth
//! already stepped this frame can't take it now, and the next frame keeps
//! the push the same whichever cloth comes first. The push waits in the
//! cloth's `pushedX/Y/Z` values, so a resumed run gives the same result.
//!
//! Cloths that meet step the frame in slices (`stepper_slices.rs`), so
//! "the next frame" above is the next slice. A whole frame late, the
//! push gave two soft balls squashed together more energy each frame than
//! it took, until they passed into each other and turned inside out.
//!
//! Two cloths attached to the same body don't meet (`tied_together`).
//!
//! Own design, provisional: the push is a slice late, a cloth meets
//! another's triangles only (a rope doesn't meet cloth yet), and cloths
//! tied to one body pass through each other.

use parry3d::math::Vector;

use super::grains::{PointMass, PointPush};
use super::{ClothRun, ClothWorld};
use crate::cloth::{ClothFrame, ClothId};
use crate::flip_cloth::{ClothSheet, ClothWalls};
use crate::values::{PUSHED_AT, PUSHED_MASS};

/// Two cloths keep this many Thicknesses apart.
const GAP_THICKNESSES: f32 = 2.0;
/// The walls' buckets, in the cloth's mean edge lengths.
const BUCKET_EDGES: f32 = 2.0;
/// The bucket when a cloth has no edges, metres.
const BUCKET: f32 = 0.05;
/// Shorter than this a move counts as none, metres.
const TINY: f32 = 1.0e-9;

/// The other cloths one cloth meets this frame, and which cloth each of
/// the walls' sheets is.
pub(super) struct Others {
    walls: ClothWalls,
    ids: Vec<ClothId>,
}

impl ClothWorld {
    /// The cloths other than `run` that it meets, where `start` has them.
    pub(super) fn others(&self, run: &ClothRun, start: &[ClothFrame]) -> Option<Others> {
        let d = &run.desc;
        if !d.meets_cloths() || !self.sheets.iter().any(|s| s.cloth == d.id) {
            return None;
        }
        let others: Vec<ClothSheet> = (self.sheets.iter())
            .filter(|s| s.cloth != d.id && !self.tied_together(d.id, s.cloth))
            .cloned()
            .collect();
        if others.is_empty() {
            return None;
        }
        let edge = if run.edges.is_empty() {
            BUCKET
        } else {
            run.edges.iter().map(|e| e.2).sum::<f32>() / run.edges.len() as f32
        };
        let walls = ClothWalls::still(&others, start, (BUCKET_EDGES * edge).max(TINY));
        (!walls.is_empty()).then(|| Others {
            walls,
            ids: others.iter().map(|s| s.cloth).collect(),
        })
    }

    /// Whether cloths `a` and `b` are attached to one body: then they
    /// don't meet. They grow from the same place (the leaves round a
    /// lettuce core), so at their roots each starts inside the other's
    /// gap; pushed apart there while the ties held them, the leaves flew
    /// off within a few frames.
    pub(super) fn tied_together(&self, a: ClothId, b: ClothId) -> bool {
        let bodies = |id: ClothId| {
            (self.cloths.iter().zip(&self.attached))
                .find(|(run, _)| run.desc.id == id)
                .map_or(&[][..], |(_, attached)| attached.as_slice())
        };
        let theirs = bodies(b);
        bodies(a)
            .iter()
            .any(|x| theirs.iter().any(|y| y.body == x.body))
    }

    /// Keeps the points of `run` off the other cloths after a substep of
    /// `h` from `prev` to `x`, and keeps what that pushed for them.
    pub(super) fn meet_cloths(
        &self,
        run: &ClothRun,
        others: &Others,
        (x, prev): (&mut [Vector], &mut [Vector]),
        h: f32,
    ) {
        let d = &run.desc;
        let gap = GAP_THICKNESSES * d.thickness.max(TINY);
        // The cloth's own masses, without what other cloths laid on it
        // this frame (`run` is laden): pushing with those, two cloths
        // that pressed on each other passed each other's mass back and
        // forth, ever more of it, until they flew apart (#2530).
        let own = (self.cloths.iter())
            .find(|r| r.desc.id == d.id)
            .map_or(&run.mass[..], |r| &r.mass[..]);
        let mut pushes = self.between.lock().unwrap_or_else(|e| e.into_inner());
        // This substep's: summed over the points that hit, then the most
        // of any substep kept.
        let mut leant: std::collections::BTreeMap<(ClothId, u32), f32> = Default::default();
        for i in 0..x.len().min(prev.len()) {
            if run.inv_mass[i] <= 0.0 {
                continue;
            }
            let was = x[i];
            let went = was - prev[i];
            let mut v = went / h;
            let crossed = others.walls.stop_with(prev[i], (&mut x[i], &mut v), h, 0.0);
            let near = others.walls.keep_apart(prev[i], &mut x[i], gap);
            let moved = x[i] - was;
            let size = moved.length();
            let Some(hit) = near.or(crossed) else {
                continue;
            };
            if size <= TINY {
                continue;
            }
            // Coulomb: the slip along the other cloth loses at most
            // `friction` times how far the point was put out.
            let n = moved / size;
            let step = x[i] - prev[i];
            let slip = step - n * step.dot(n);
            let along = slip.length();
            if d.friction > 0.0 && along > TINY {
                x[i] -= slip * ((d.friction * size).min(along) / along);
            }
            // Put out, it keeps no speed away from the other cloth that
            // the putting out gave it (its velocity comes from how far it
            // moved). A point that was already leaving keeps that speed:
            // taking it off too held a soft ball that had bounced to the
            // ball it left.
            let away = (x[i] - prev[i]).dot(n) - went.dot(n).max(0.0);
            if away > 0.0 {
                prev[i] += n * away;
            }
            let mass = own.get(i).copied().unwrap_or(run.mass[i]);
            let push = -((x[i] - prev[i]) - went) * (mass / h);
            let Some(&cloth) = others.ids.get(hit.sheet as usize) else {
                continue;
            };
            for (p, w) in hit.points.iter().zip(hit.weights) {
                pushes.push((cloth, *p, push * w));
                *leant.entry((cloth, *p)).or_default() += mass * w;
            }
        }
        drop(pushes);
        let mut most = self.between_mass.lock().unwrap_or_else(|e| e.into_inner());
        for (at, m) in leant {
            let was = most.entry(at).or_default();
            *was = was.max(m);
        }
    }

    /// Every cloth has stepped from `start` to `state`: a point of one
    /// that ended on the other side of another cloth than it started goes
    /// back to its side (`ClothWalls::resettle`), since each met the
    /// others where they started the frame.
    pub(super) fn resettle_cloths(&self, start: &[ClothFrame], state: &mut [ClothFrame]) {
        for i in 0..state.len() {
            let id = state[i].cloth;
            let Some(run) = self.cloths.iter().find(|r| r.desc.id == id) else {
                continue;
            };
            let Some(Others { walls: before, .. }) = self.others(run, start) else {
                continue;
            };
            let others: Vec<ClothSheet> = (self.sheets.iter())
                .filter(|s| s.cloth != id)
                .cloned()
                .collect();
            let after = ClothWalls::new(&others, state, 0.0, before.dx());
            let Some(first) = start.iter().find(|c| c.cloth == id) else {
                continue;
            };
            let from = &first.positions;
            let c = &mut state[i];
            if from.len() != c.positions.len() {
                continue;
            }
            before.resettle(
                &after,
                |p| from.get(p).copied(),
                (&mut c.positions, &mut c.velocities),
            );
        }
    }

    /// The pushes kept this frame, left on their cloths for the next.
    pub(super) fn leave_pushes(&self, state: &mut [ClothFrame]) {
        let all = std::mem::take(&mut *self.between.lock().unwrap_or_else(|e| e.into_inner()));
        let leant =
            std::mem::take(&mut *self.between_mass.lock().unwrap_or_else(|e| e.into_inner()));
        if all.is_empty() {
            return;
        }
        for cloth in state.iter_mut() {
            let n = cloth.positions.len();
            let mine: Vec<&(ClothId, u32, Vector)> = (all.iter())
                .filter(|(c, p, _)| *c == cloth.cloth && (*p as usize) < n)
                .collect();
            if mine.is_empty() {
                continue;
            }
            for (a, name) in PUSHED_AT.iter().enumerate() {
                let channel = cloth.values.channel_mut(name, n);
                channel.iter_mut().for_each(|c| *c = 0.0);
                for (_, p, push) in &mine {
                    channel[*p as usize] += push[a];
                }
            }
            // What leant on a point in the slice: the most from any one
            // substep's hits, summed over the points that hit it then.
            let channel = cloth.values.channel_mut(PUSHED_MASS, n);
            channel.iter_mut().for_each(|c| *c = 0.0);
            for ((_, p), m) in leant
                .iter()
                .filter(|((c, p), _)| *c == cloth.cloth && (*p as usize) < n)
            {
                channel[*p as usize] = *m;
            }
        }
    }
}

/// The pushes other cloths left on `cloth` in the frame before, taken off
/// it.
pub(super) fn take_pushes(cloth: &mut ClothFrame) -> (Vec<PointPush>, Vec<PointMass>) {
    let leant: Vec<PointMass> = (cloth.values.get(PUSHED_MASS))
        .map(|m| {
            (m.iter().enumerate())
                .filter(|(_, m)| **m > 0.0)
                .map(|(i, m)| (cloth.cloth, i as u32, *m))
                .collect()
        })
        .unwrap_or_default();
    (cloth.values.channels).retain(|c| c.name != PUSHED_MASS);
    (pushes_of(cloth), leant)
}

fn pushes_of(cloth: &mut ClothFrame) -> Vec<(ClothId, u32, [f32; 3])> {
    let values = &mut cloth.values;
    let channels: Vec<Option<Vec<f32>>> = (PUSHED_AT.iter())
        .map(|name| values.get(name).map(<[f32]>::to_vec))
        .collect();
    if channels.iter().all(Option::is_none) {
        return Vec::new();
    }
    values
        .channels
        .retain(|c| !PUSHED_AT.contains(&c.name.as_str()));
    let n = cloth.positions.len();
    let at = |a: usize, i: usize| {
        (channels[a].as_ref())
            .and_then(|c| c.get(i))
            .copied()
            .unwrap_or(0.0)
    };
    (0..n)
        .map(|i| [at(0, i), at(1, i), at(2, i)])
        .enumerate()
        .filter(|(_, p)| p.iter().any(|c| *c != 0.0))
        .map(|(i, p)| (cloth.cloth, i as u32, p))
        .collect()
}
