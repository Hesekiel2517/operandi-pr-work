//! What sand, snow and the other materials do to cloth that pushes bodies
//! (`mpm_cloth.rs` has the material's side).
//!
//! The material steps first and hands over, per cloth point, the momentum
//! its points lost stopping at the cloth. The cloth takes it spread over
//! its substeps. The two take turns slice by slice through the frame
//! (`stepper_slices.rs`), so "the frame" below is one slice of it. Taken
//! on the cloth's own mass, a frame's weight of a heap on a light sheet
//! moved the sheet far more than the heap would move, and the next frame
//! the sheet sprang back through it. So the point is laden for the frame
//! with the mass that impulse would hold up against gravity (at least
//! `LEAST_FALL`): the springs then move the sheet and its load together,
//! a heap at rest weighs on it as much as it should, and no push moves a
//! point faster than the material that gave it. Gravity on a laden point
//! leaves out what the push's share along gravity holds up, since the
//! impulse already carries that weight.
//!
//! Own design, provisional: the material meets the cloth where it was at
//! the slice's start, and a fast clump that lands loads the point by more
//! than its mass, so the sheet takes the blow more slowly than it would.
//! XPBD cloth (one projection per spring and substep) gives under a point
//! laden far beyond its neighbours: a heap many times the sheet's weight
//! stays on it but keeps it shaking; VBD cloth comes to rest.

use parry3d::math::Vector;
use std::sync::Mutex;

use super::ClothRun;
use crate::cloth::ClothId;

/// A push on one cloth point: the cloth, the point, the impulse (N·s).
pub(crate) type PointPush = (ClothId, u32, [f32; 3]);
/// Another cloth's push on one cloth point: as [`PointPush`], and how
/// much of the pushing cloth's mass pressed on the point (kg).
pub(crate) type ClothPush = (ClothId, u32, [f32; 3], f32);

/// Below this (m/s²) the load is counted as if gravity were this strong,
/// so that without gravity a push still meets a mass.
const LEAST_FALL: f32 = 1.0;
/// Shorter than this an impulse counts as none, N·s.
const TINY: f32 = 1.0e-12;

/// The material's push on one cloth this frame, per point.
pub(super) struct Grains {
    push: Vec<Vector>,
    /// The mass the push would hold up for a frame, kg: the point is
    /// laden with it.
    pub load: Vec<f32>,
    /// The mass whose weight is in the push, kg: all of the load for a
    /// push down (a heap's, which shakes sideways too), none for a push
    /// from below (a cloth lifting another).
    weight: Vec<f32>,
}

impl Grains {
    /// The pushes on cloth `id` with `n` points, from material in `all`
    /// and from other cloths in `cloths`; `None` when there is none.
    /// `gravity`: on the cloth, `frame_seconds`: the frame's length.
    pub fn of(
        (all, cloths): (&[PointPush], &[ClothPush]),
        (id, own): (ClothId, &[f32]),
        fall: Vector,
        frame_seconds: f32,
    ) -> Option<Grains> {
        let n = own.len();
        let mut push = vec![Vector::ZERO; n];
        let mut any = false;
        for (cloth, p, v) in all {
            if *cloth == id && (*p as usize) < n {
                push[*p as usize] += Vector::from_array(*v);
                any = true;
            }
        }
        // Another cloth's push is only the share of the hit that cloth
        // didn't take itself (`cloth_cloth.rs`). The point takes it with
        // the mass that pressed on it as its load: a heavy body's push
        // taken on a light sheet's own mass, a frame late, threw the sheet
        // up into the body and blew both apart (#2530). With the mass
        // known, a fast hit isn't mistaken for a heavy load either.
        let mut hit = vec![Vector::ZERO; n];
        let mut pressing = vec![0.0f32; n];
        for (cloth, p, v, kg) in cloths {
            if *cloth == id && (*p as usize) < n {
                hit[*p as usize] += Vector::from_array(*v);
                pressing[*p as usize] += kg.max(0.0);
                any = true;
            }
        }
        if !any {
            return None;
        }
        // The pushing cloth has already taken its own speed to the
        // point's; carrying that cloth's mass, the point moves with it, so
        // of the push it takes only its own mass's share. Taken whole,
        // both swapped speeds every slice and a hammock under a heavy box
        // shook at 1 m/s and more.
        for ((h, kg), own) in hit.iter_mut().zip(&pressing).zip(own) {
            if *kg > 0.0 && *own > 0.0 {
                *h *= own / (own + kg);
            }
        }
        let per_kg = fall.length().max(LEAST_FALL) * frame_seconds.max(TINY);
        let down = fall.normalize_or_zero();
        // How much of a push's mass its share along gravity holds up.
        let held_up = |j: &Vector| match down == Vector::ZERO {
            true => j.length() / per_kg,
            false => j.dot(down).max(0.0) / per_kg,
        };
        let load = (push.iter().zip(&pressing))
            .map(|(j, kg)| j.length() / per_kg + kg)
            .collect();
        // Only the push's share along gravity holds the load up. Counted
        // whole, a push across a sloping sheet lifted it as well (`apply`
        // takes gravity off the weight), which shook a hammock under a heap
        // apart once the push came every slice (`stepper_slices.rs`). A
        // cloth holds up no more than the mass that pressed on it: the
        // rest of its push is a hit.
        let weight = (push.iter().zip(hit.iter().zip(&pressing)))
            .map(|(j, (h, kg))| held_up(j) + held_up(h).min(*kg))
            .collect();
        for (p, h) in push.iter_mut().zip(hit) {
            *p += h;
        }
        Some(Grains { push, load, weight })
    }

    /// The velocity change in one of `substeps` substeps on `laden` (the
    /// cloth with its load): the push's share, less gravity's on the
    /// weight it holds up.
    pub fn apply(&self, laden: &ClothRun, substeps: u32, fall: Vector, dv: &mut [Vector]) {
        let share = 1.0 / substeps.max(1) as f32;
        for (i, d) in dv.iter_mut().enumerate() {
            let w = laden.inv_mass.get(i).copied().unwrap_or(0.0);
            if w <= 0.0 || self.push.get(i).is_none_or(|j| j.length() <= TINY) {
                continue;
            }
            *d += (self.push[i] * share - fall * self.weight[i]) * w;
        }
    }
}

impl ClothRun {
    /// This cloth for one frame with `load` more mass on each free point.
    pub(super) fn laden(&self, load: &[f32]) -> ClothRun {
        let mut mass = self.mass.clone();
        let mut inv_mass = self.inv_mass.clone();
        for (i, extra) in load.iter().enumerate().take(mass.len()) {
            if inv_mass[i] > 0.0 && *extra > 0.0 {
                mass[i] += extra;
                inv_mass[i] = 1.0 / mass[i];
            }
        }
        ClothRun {
            desc: self.desc.clone(),
            inv_mass,
            mass,
            edges: self.edges.clone(),
            bends: self.bends.clone(),
            pins: self.pins.clone(),
            tethers: self.tethers.clone(),
            volume: self.volume,
            closed: self.closed,
            hold: self.hold,
            neighbours: self.neighbours.clone(),
            rest: self.rest.clone(),
            edge_scale: self.edge_scale.clone(),
            bend_scale: self.bend_scale.clone(),
            springs: self.springs.clone(),
            extensions: self.extensions.clone(),
            extras: self.extras.clone(),
            rods: self.rods.clone(),
            cut: Mutex::new(None),
        }
    }
}
