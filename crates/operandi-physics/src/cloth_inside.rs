//! Keeps the points of one cloth on their side of a closed one (a soft
//! body's skin, a ball): whoever was outside when the slice began ends it
//! outside, and what a closed cloth holds stays in.
//!
//! The nearest triangle can't tell the sides of a closed skin once it
//! folds: with two soft balls dropped on each other from a metre, a point
//! near a crease was "put back" (`ClothWalls::resettle`) through the skin
//! into the other ball, got pushed on inwards from there, and both balls
//! turned inside out within a few frames. A closed skin has an inside
//! that a ray can count, whichever triangle is nearest.

use std::collections::HashMap;

use parry3d::math::Vector;
use parry3d::query::PointQueryWithLocation;
use parry3d::shape::Triangle;

use super::between::{Contact, Shares};
use super::{ClothRun, ClothWorld};
use crate::cloth::{ClothFrame, ClothId};
use crate::flip_cloth::ClothSheet;

/// Rounds over all pairs at most: putting a point of one cloth out moves
/// the other's skin, which can take in another point.
const ROUNDS: usize = 4;
/// How far past the skin a point goes, in its cloth's Thicknesses.
const PAST_SKIN: f32 = 0.5;
/// Columns along each side of a [`Skin`]'s grid at most.
const MOST_COLUMNS: f32 = 64.0;
/// Shorter than this a length counts as none, metres.
const TINY: f32 = 1.0e-9;

/// A closed cloth where a frame has it, its triangles sorted into columns
/// along X so that a point's ray meets only a few of them.
struct Skin<'a> {
    triangles: &'a [[u32; 3]],
    at: &'a [[f32; 3]],
    lo: Vector,
    hi: Vector,
    cell: f32,
    columns: HashMap<[i32; 2], Vec<u32>>,
}

impl<'a> Skin<'a> {
    fn new(triangles: &'a [[u32; 3]], at: &'a [[f32; 3]]) -> Option<Skin<'a>> {
        let points = || at.iter().map(|p| Vector::from_array(*p));
        if points().any(|p| !p.is_finite())
            || triangles.iter().flatten().any(|k| *k as usize >= at.len())
        {
            return None;
        }
        let lo = points().reduce(Vector::min)?;
        let hi = points().reduce(Vector::max)?;
        let across = (hi - lo).y.max((hi - lo).z);
        let side = (triangles.len() as f32).sqrt().clamp(1.0, MOST_COLUMNS);
        let mut skin = Skin {
            triangles,
            at,
            lo,
            hi,
            cell: (across / side).max(TINY),
            columns: HashMap::new(),
        };
        for n in 0..triangles.len() {
            let t = skin.corners(n);
            let a = skin.column(t[0].min(t[1]).min(t[2]));
            let b = skin.column(t[0].max(t[1]).max(t[2]));
            for y in a[0]..=b[0] {
                for z in a[1]..=b[1] {
                    skin.columns.entry([y, z]).or_default().push(n as u32);
                }
            }
        }
        Some(skin)
    }

    fn corners(&self, n: usize) -> [Vector; 3] {
        self.triangles[n].map(|k| Vector::from_array(self.at[k as usize]))
    }

    fn column(&self, p: Vector) -> [i32; 2] {
        [p.y - self.lo.y, p.z - self.lo.z].map(|c| (c / self.cell).floor() as i32)
    }

    /// Whether `p` is inside: a ray from it along X leaves the skin more
    /// often than it enters it, or the other way round.
    fn holds(&self, p: Vector) -> bool {
        if p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() {
            return false;
        }
        let mut turns = 0;
        for &n in self.columns.get(&self.column(p)).into_iter().flatten() {
            let t = self.corners(n as usize);
            if let Some((x, way)) = across_yz(p, &t)
                && x > p.x
            {
                turns += way;
            }
        }
        turns != 0
    }

    /// The place on the skin nearest to `p`, its triangle and its weights.
    fn nearest(&self, p: Vector) -> Option<(Vector, [u32; 3], [f32; 3])> {
        let mut best: Option<(f32, usize)> = None;
        let mut found = None;
        for n in 0..self.triangles.len() {
            let [a, b, c] = self.corners(n);
            let (on, place) = Triangle::new(a, b, c).project_local_point_and_get_location(p, false);
            let off = (on.point - p).length_squared();
            if best.is_some_and(|(d, _)| off >= d) {
                continue;
            }
            let Some(weights) = place.barycentric_coordinates() else {
                continue;
            };
            best = Some((off, n));
            found = Some((on.point, self.triangles[n], weights));
        }
        found
    }
}

/// Where the line through `p` along X goes through `t`, and which way
/// round the triangle lies as seen along it. An edge shared by two
/// triangles counts for exactly one of them: each edge is always taken
/// from its lower corner, so both see the same rounding.
fn across_yz(p: Vector, t: &[Vector; 3]) -> Option<(f32, i32)> {
    let edge = |a: Vector, b: Vector| {
        let flip = (b.y, b.z, b.x) < (a.y, a.z, a.x);
        let (a, b) = if flip { (b, a) } else { (a, b) };
        let s = (b.y - a.y) * (p.z - a.z) - (b.z - a.z) * (p.y - a.y);
        let left = s >= 0.0;
        (if flip { -s } else { s }, left != flip)
    };
    let (w2, a) = edge(t[0], t[1]);
    let (w0, b) = edge(t[1], t[2]);
    let (w1, c) = edge(t[2], t[0]);
    if a != b || b != c {
        return None;
    }
    let sum = w0 + w1 + w2;
    if sum == 0.0 {
        return None;
    }
    let x = (t[0].x * w0 + t[1].x * w1 + t[2].x * w2) / sum;
    Some((x, if a { 1 } else { -1 }))
}

impl ClothWorld {
    /// The points of each cloth that went through another's closed skin
    /// over the slice (`start` to `state`) go back through it at its
    /// nearest place, both sides sharing the move and the closing speed by
    /// their masses. One that began the slice inside belongs inside: what
    /// a bag holds, or a scene built with the two overlapping.
    pub(super) fn keep_sides(&self, start: &[ClothFrame], state: &mut [ClothFrame]) {
        let skins: Vec<&ClothSheet> = self.sheets.iter().filter(|s| s.closed).collect();
        if skins.is_empty() {
            return;
        }
        for _ in 0..ROUNDS {
            let mut moved = false;
            for skin in &skins {
                for run in &self.cloths {
                    let id = run.desc.id;
                    if id == skin.cloth
                        || !run.desc.meets_cloths()
                        || self.tied_together(id, skin.cloth)
                    {
                        continue;
                    }
                    moved |= self.keep_side(run, skin, start, state);
                }
            }
            if !moved {
                break;
            }
        }
    }

    /// [`Self::keep_sides`] for one cloth and one skin; whether any point
    /// was on the wrong side.
    fn keep_side(
        &self,
        run: &ClothRun,
        sheet: &ClothSheet,
        start: &[ClothFrame],
        state: &mut [ClothFrame],
    ) -> bool {
        let find = |list: &[ClothFrame], id: ClothId| list.iter().position(|c| c.cloth == id);
        let Some(theirs) = self.cloths.iter().find(|r| r.desc.id == sheet.cloth) else {
            return false;
        };
        let at = |list: &[ClothFrame]| Some((find(list, run.desc.id)?, find(list, sheet.cloth)?));
        let (Some((a, b)), Some((a0, b0))) = (at(state), at(start)) else {
            return false;
        };
        let (now, before) = (&state[a].positions, &start[a0].positions);
        let (Some(skin), Some(first)) = (
            Skin::new(&sheet.triangles, &state[b].positions),
            Skin::new(&sheet.triangles, &start[b0].positions),
        ) else {
            return false;
        };
        let mut shares = Shares::default();
        let mut any = false;
        for (i, (p, was)) in now.iter().zip(before).enumerate() {
            let p = Vector::from_array(*p);
            if skin.holds(p) == first.holds(Vector::from_array(*was)) {
                continue;
            }
            let Some((on, corners, weights)) = skin.nearest(p) else {
                continue;
            };
            let off = on - p;
            let far = off.length();
            if far <= TINY {
                continue;
            }
            any = true;
            let past = PAST_SKIN * run.desc.thickness.max(TINY);
            let contact = Contact {
                point: (run, i as u32),
                corners: (theirs, corners, weights),
                change: off * ((far + past) / far),
            };
            self.share_contact(&contact, state, &mut shares);
        }
        shares.apply(state);
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit cube's corners and its twelve triangles, facing out.
    fn cube() -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
        let points = (0..8)
            .map(|i| [i & 1, (i >> 1) & 1, (i >> 2) & 1].map(|b| b as f32))
            .collect();
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let triangles = (quads.iter())
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect();
        (points, triangles)
    }

    #[test]
    fn a_skin_tells_inside_from_outside_also_on_its_edges() {
        let (points, triangles) = cube();
        assert!(crate::cloth_hold::closed(&triangles));
        let skin = Skin::new(&triangles, &points).expect("a skin");
        // The rays through the middle go exactly through the diagonal two
        // triangles share, those at 0.25 don't.
        for y in [0.25, 0.5, 0.75] {
            for z in [0.25, 0.5, 0.75] {
                assert!(skin.holds(Vector::new(0.4, y, z)), "{y} {z}");
                assert!(!skin.holds(Vector::new(-0.4, y, z)), "{y} {z}");
                assert!(!skin.holds(Vector::new(1.4, y, z)), "{y} {z}");
            }
        }
        let (on, _, weights) = skin.nearest(Vector::new(0.9, 0.5, 0.4)).expect("a place");
        assert!((on - Vector::new(1.0, 0.5, 0.4)).length() < 1.0e-5, "{on}");
        assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1.0e-5);
    }
}
