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
//! another's triangles and ropes (`cloth_strands.rs`), and cloths tied
//! to one body pass through each other.

use parry3d::math::Vector;

use super::grains::ClothPush;
use super::{ClothRun, ClothWorld};
use crate::cloth::{ClothFrame, ClothId};
use crate::cloth_strands::{StrandHit, Strands};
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
/// the walls' sheets is; their ropes (`cloth_strands.rs`).
pub(super) struct Others {
    walls: ClothWalls,
    ids: Vec<ClothId>,
    strands: Option<Strands>,
}

impl ClothWorld {
    /// The cloths other than `run` that it meets, where `start` has them.
    pub(super) fn others(&self, run: &ClothRun, start: &[ClothFrame]) -> Option<Others> {
        let d = &run.desc;
        let mine = self.sheets.iter().any(|s| s.cloth == d.id)
            || self.strands.iter().any(|s| s.cloth == d.id);
        if !d.meets_cloths() || !mine {
            return None;
        }
        let others: Vec<ClothSheet> = (self.sheets.iter())
            .filter(|s| s.cloth != d.id && !self.tied_together(d.id, s.cloth))
            .cloned()
            .collect();
        let edge = if run.edges.is_empty() {
            BUCKET
        } else {
            run.edges.iter().map(|e| e.2).sum::<f32>() / run.edges.len() as f32
        };
        let dx = (BUCKET_EDGES * edge).max(TINY);
        let walls = ClothWalls::still(&others, start, dx);
        let ropes: Vec<crate::cloth_strands::Strand> = (self.strands.iter())
            .filter(|s| !self.tied_together(d.id, s.cloth))
            .cloned()
            .collect();
        let strands = Strands::still(&ropes, d.id, start, dx);
        (!walls.is_empty() || strands.is_some()).then(|| Others {
            walls,
            ids: others.iter().map(|s| s.cloth).collect(),
            strands,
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

    /// Whether more than one cloth meets the others (`cloth_cloth.rs`).
    pub(super) fn cloths_meet(&self) -> bool {
        let mut ids: Vec<ClothId> = (self.sheets.iter().map(|s| s.cloth))
            .chain(self.strands.iter().map(|s| s.cloth))
            .collect();
        ids.sort_unstable_by_key(|c| c.0);
        ids.dedup();
        ids.len() > 1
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
        // forth, ever more of it, until they flew apart.
        let own = (self.cloths.iter())
            .find(|r| r.desc.id == d.id)
            .map_or(&run.mass[..], |r| &r.mass[..]);
        let substeps = self.substeps_of(d) as f32;
        let mut pushes = self.between.lock().unwrap_or_else(|e| e.into_inner());
        // A rope leaves an XPBD sheet to meet it (its triangles against
        // the rope's pieces in `meet_strands`): met from both sides, a
        // heavy line and a light sheet each put themselves out and pushed
        // the other, and the line threw the sheet off within a second.
        let rope = d.triangles.is_empty() && !d.lines.is_empty();
        for i in 0..x.len().min(prev.len()) {
            if run.inv_mass[i] <= 0.0 {
                continue;
            }
            let was = x[i];
            let went = was - prev[i];
            let mut v = went / h;
            let crossed = others.walls.stop_with(prev[i], (&mut x[i], &mut v), h, 0.0);
            let near = others.walls.keep_apart(prev[i], &mut x[i], gap);
            if let Some(hit) = near.or(crossed) {
                if rope && self.meets_ropes(others.ids.get(hit.sheet as usize)) {
                    x[i] = was;
                    continue;
                }
                let mass = own.get(i).copied().unwrap_or(run.mass[i]);
                let Some(push) = put_out(run, i, (was, went), (x, prev), (h, mass)) else {
                    continue;
                };
                let Some(&cloth) = others.ids.get(hit.sheet as usize) else {
                    continue;
                };
                // The mass that pressed, a substep's share of it, so a
                // point pressed through the whole frame carries all of it.
                let kg = mass / substeps;
                for (p, w) in hit.points.iter().zip(hit.weights) {
                    pushes.push((cloth, *p, push * w, kg * w));
                }
            }
        }
        // A VBD cloth put off a rope after its solve was pulled back in
        // every substep and threw itself off within half a second (with
        // contact planes in the solve as well), so it doesn't meet ropes
        // yet.
        if let Some(strands) = others.strands.as_ref().filter(|_| run.springs.is_none()) {
            meet_strands(run, strands, (x, prev), (gap, h, own), &mut pushes);
        }
    }

    /// Whether the cloth `id` meets ropes itself (an XPBD cloth;
    /// `meet_cloths` leaves VBD cloths off ropes).
    fn meets_ropes(&self, id: Option<&ClothId>) -> bool {
        id.is_some_and(|id| (self.cloths.iter()).any(|r| r.desc.id == *id && r.springs.is_none()))
    }

    /// Every cloth has stepped from `start` to `state`: a point of one
    /// that ended on the other side of another cloth than it started goes
    /// back to its side (`ClothWalls::resettle`), since each met the
    /// others where they started the frame.
    pub(super) fn resettle_cloths(&self, start: &[ClothFrame], state: &mut [ClothFrame]) {
        // XPBD ropes (`meet_cloths` leaves VBD cloths off ropes).
        let ropes: Vec<crate::cloth_strands::Strand> = (self.strands.iter())
            .filter(|s| (self.cloths.iter()).any(|r| r.desc.id == s.cloth && r.springs.is_none()))
            .cloned()
            .collect();
        let gaps: Vec<(ClothId, f32)> = (self.cloths.iter())
            .map(|r| (r.desc.id, GAP_THICKNESSES * r.desc.thickness.max(TINY)))
            .collect();
        crate::cloth_strands::resettle(&ropes, start, state, &gaps);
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
        if all.is_empty() {
            return;
        }
        for cloth in state.iter_mut() {
            let n = cloth.positions.len();
            let mine: Vec<&(ClothId, u32, Vector, f32)> = (all.iter())
                .filter(|(c, p, ..)| *c == cloth.cloth && (*p as usize) < n)
                .collect();
            if mine.is_empty() {
                continue;
            }
            for (a, name) in PUSHED_AT.iter().enumerate() {
                let channel = cloth.values.channel_mut(name, n);
                channel.iter_mut().for_each(|c| *c = 0.0);
                for (_, p, push, _) in &mine {
                    channel[*p as usize] += push[a];
                }
            }
            let channel = cloth.values.channel_mut(PUSHED_MASS, n);
            channel.iter_mut().for_each(|c| *c = 0.0);
            for (_, p, _, kg) in &mine {
                channel[*p as usize] += kg;
            }
        }
    }
}

/// Coulomb friction and the lost speed away from what the point `i` was
/// just put out of, from `was` (where the substep left it, `went` from
/// `prev`) to `x`; the momentum that took at its own `mass` (without
/// what other cloths laid on it), for what put it out.
fn put_out(
    run: &ClothRun,
    i: usize,
    (was, went): (Vector, Vector),
    (x, prev): (&mut [Vector], &mut [Vector]),
    (h, mass): (f32, f32),
) -> Option<Vector> {
    let moved = x[i] - was;
    let size = moved.length();
    if size <= TINY {
        return None;
    }
    // Coulomb: the slip along the other cloth loses at most `friction`
    // times how far the point was put out.
    let n = moved / size;
    let step = x[i] - prev[i];
    let slip = step - n * step.dot(n);
    let along = slip.length();
    if run.desc.friction > 0.0 && along > TINY {
        x[i] -= slip * ((run.desc.friction * size).min(along) / along);
    }
    // Put out, it keeps no speed away from the other cloth that the
    // putting out gave it (its velocity comes from how far it moved). A
    // point that was already leaving keeps that speed: taking it off too
    // held a soft ball that had bounced to the ball it left.
    let away = (x[i] - prev[i]).dot(n) - went.dot(n).max(0.0);
    if away > 0.0 {
        prev[i] += n * away;
    }
    Some(-((x[i] - prev[i]) - went) * (mass / h))
}

/// Keeps the points and rope pieces of `run` off the other cloths' ropes
/// (`cloth_strands.rs`) after a substep of `h`, `gap` apart, and keeps
/// what that pushed for them.
fn meet_strands(
    run: &ClothRun,
    strands: &Strands,
    (x, prev): (&mut [Vector], &mut [Vector]),
    (gap, h, own): (f32, f32, &[f32]),
    pushes: &mut Vec<(ClothId, u32, Vector, f32)>,
) {
    let w = &run.inv_mass;
    let mass = |i: usize| own.get(i).copied().unwrap_or(run.mass[i]);
    // A rope takes the push whole, with none of the pressing mass laid on
    // it, unlike a sheet (`meet_cloths`). Laden with a sheet's mass, a
    // clothesline let the sheet hanging over it slide off within a second
    // (hanging past two seconds without), so provisional until that is
    // understood; a heavy sheet on a light rope may take the blow too hard.
    let give = |hit: StrandHit, push: Vector, pushes: &mut Vec<_>| {
        if let Some(cloth) = strands.cloth(hit.strand) {
            for (p, share) in hit.points.iter().zip(hit.weights) {
                pushes.push((cloth, *p, push * share, 0.0));
            }
        }
    };
    for i in 0..x.len().min(prev.len()) {
        if w[i] <= 0.0 {
            continue;
        }
        let (was, went) = (x[i], x[i] - prev[i]);
        if let Some(hit) = strands.keep_off_point(&mut x[i], gap)
            && let Some(push) = put_out(run, i, (was, went), (x, prev), (h, mass(i)))
        {
            give(hit, push, pushes);
        }
    }
    for line in &run.desc.lines {
        let [a, b] = line.map(|i| i as usize);
        let (wa, wb) = (
            w.get(a).copied().unwrap_or(0.0),
            w.get(b).copied().unwrap_or(0.0),
        );
        if wa + wb <= 0.0 || a.max(b) >= x.len().min(prev.len()) {
            continue;
        }
        let Some((out, s, hit)) = strands.keep_off_piece((x[a], x[b]), (prev[a], prev[b]), gap)
        else {
            continue;
        };
        // The two ends share the move so that the nearest point goes out
        // the whole way (as `collide_spans` puts a piece off a body).
        let (ka, kb) = (1.0 - s, s);
        let sum = wa * ka * ka + wb * kb * kb;
        if sum <= TINY {
            continue;
        }
        let moves = [(a, ka, wa), (b, kb, wb)];
        give(
            hit,
            shift(run, &moves, out / sum, (x, prev), (h, &mass)),
            pushes,
        );
    }
    for tri in &run.desc.triangles {
        let [a, b, c] = tri.map(|i| i as usize);
        if a.max(b).max(c) >= x.len().min(prev.len()) || w[a] + w[b] + w[c] <= 0.0 {
            continue;
        }
        let (now, was) = ([x[a], x[b], x[c]], [prev[a], prev[b], prev[c]]);
        let Some((out, k, hit)) = strands.keep_off_triangle(now, was, gap) else {
            continue;
        };
        let sum = w[a] * k[0] * k[0] + w[b] * k[1] * k[1] + w[c] * k[2] * k[2];
        if sum <= TINY {
            continue;
        }
        let moves = [(a, k[0], w[a]), (b, k[1], w[b]), (c, k[2], w[c])];
        give(
            hit,
            shift(run, &moves, out / sum, (x, prev), (h, &mass)),
            pushes,
        );
    }
}

/// Moves each point of `moves` (index, weight at the contact, inverse
/// mass) by `out` times its weight and inverse mass, with friction
/// (`put_out`, at each point's own `mass`); the momentum that took, for
/// what put them out.
fn shift(
    run: &ClothRun,
    moves: &[(usize, f32, f32)],
    out: Vector,
    (x, prev): (&mut [Vector], &mut [Vector]),
    (h, mass): (f32, &dyn Fn(usize) -> f32),
) -> Vector {
    let mut push = Vector::ZERO;
    for &(i, k, w) in moves {
        if k * w <= 0.0 {
            continue;
        }
        let (was, went) = (x[i], x[i] - prev[i]);
        x[i] += out * (k * w);
        push += put_out(run, i, (was, went), (x, prev), (h, mass(i))).unwrap_or(Vector::ZERO);
    }
    push
}

/// The pushes other cloths left on `cloth` in the frame before, taken off
/// it.
pub(super) fn take_pushes(cloth: &mut ClothFrame) -> Vec<ClothPush> {
    let values = &mut cloth.values;
    // A frame from before pushes carried mass has none: 0 kg.
    let channels: Vec<Option<Vec<f32>>> = (PUSHED_AT.iter().chain([&PUSHED_MASS]))
        .map(|name| values.get(name).map(<[f32]>::to_vec))
        .collect();
    if channels[..3].iter().all(Option::is_none) {
        return Vec::new();
    }
    values
        .channels
        .retain(|c| !PUSHED_AT.contains(&c.name.as_str()) && c.name != PUSHED_MASS);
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
        .map(|(i, p)| (cloth.cloth, i as u32, p, at(3, i)))
        .collect()
}
