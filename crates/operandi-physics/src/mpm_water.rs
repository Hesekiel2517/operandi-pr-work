//! What liquid does to sand, snow and the other materials (both with
//! Push Bodies on; `flip_matter.rs` has the liquid's side): under water
//! a point weighs less by the water it displaces, so sand sinks more
//! slowly than it falls and snow floats, and the water drags it towards
//! its own velocity, so a current washes the top of a heap away.
//!
//! The material steps before the liquid, so it meets the water as it was
//! at the frame's start. A point is under water as deep as the highest
//! water particle in the columns of voxels around it is above it (so the
//! points inside a heap under water are buoyed too, though the water is
//! kept out of the heap); it is dragged towards the velocity of the water
//! around it, or towards rest where none is.
//!
//! Own design, provisional: the drag rate is a guess, the water doesn't
//! feel the drag back, and water above a dry heap that a wall holds up
//! would buoy the heap too.

use std::collections::HashMap;

use parry3d::math::Vector;
use rayon::prelude::*;

use super::{MpmRun, MpmWorld, POINTS_PER_TASK, State};
use crate::cloth_liquid::{LiquidField, LiquidOf};
use crate::flip::FlipFrame;

/// Water's density, kg/m³ (until a liquid has its own).
const WATER_DENSITY: f32 = 1000.0;
/// How far around a point (in voxels, along x and z) the water level is
/// looked for.
const LEVEL_COLUMNS: i32 = 4;
/// How fast water drags a point under it to its own velocity, 1/s.
/// Provisional: sand then settles at about 0.3 m/s.
const WATER_DRAG: f32 = 12.0;

/// The water the material meets this frame.
#[derive(Default)]
pub(super) struct Water {
    field: LiquidField,
    /// Per liquid, its voxel size and, per column of voxels (x, z), the
    /// highest particle in it.
    tops: Vec<(f32, HashMap<[i32; 2], f32>)>,
}

impl Water {
    /// The liquids `of` as their particles are in `flips`.
    fn new(of: &[LiquidOf], flips: &[FlipFrame]) -> Water {
        let tops = (of.iter())
            .filter_map(|l| {
                let frame = flips.iter().find(|f| f.flip == l.flip)?;
                let mut top: HashMap<[i32; 2], f32> = HashMap::new();
                for p in &frame.positions {
                    let key = [(p[0] / l.dx).floor() as i32, (p[2] / l.dx).floor() as i32];
                    let y = top.entry(key).or_insert(f32::NEG_INFINITY);
                    *y = y.max(p[1]);
                }
                Some((l.dx, top))
            })
            .collect();
        Water {
            field: LiquidField::of_frames(of, flips),
            tops,
        }
    }

    /// How deep `x` is under water, in `size`s (0 to 1): under the
    /// highest water within [`LEVEL_COLUMNS`] columns, since a lump
    /// pushes the water out of its own columns.
    fn under(&self, x: Vector, size: f32) -> f32 {
        let mut best = 0.0f32;
        let r = LEVEL_COLUMNS;
        for (dx, top) in &self.tops {
            let key = [(x.x / dx).floor() as i32, (x.z / dx).floor() as i32];
            for dk in -r..=r {
                for di in -r..=r {
                    if let Some(&y) = top.get(&[key[0] + di, key[1] + dk]) {
                        best = best.max(((y - x.y) / size.max(1.0e-6) + 0.5).clamp(0.0, 1.0));
                    }
                }
            }
        }
        best
    }
}

impl MpmWorld {
    /// Where the liquids are as the frame starts; the stepper hands them
    /// over before each step.
    pub fn see_liquids(&mut self, flips: &[FlipFrame]) {
        if !self.liquids.is_empty() {
            self.water = Water::new(&self.liquids, flips);
        }
    }

    /// Whether `run` meets liquid.
    pub(super) fn wets(&self, run: &MpmRun) -> bool {
        !self.liquids.is_empty() && run.desc.push_bodies && run.desc.collide
    }

    /// The water's lift and drag on the points of `s` over `dt`.
    pub(super) fn soak(&self, run: &MpmRun, s: &mut State, dt: f32) {
        if !self.wets(run) || self.water.tops.is_empty() {
            return;
        }
        let d = &run.desc;
        let lighter = WATER_DENSITY / d.density.max(1.0e-6);
        let lift = -self.gravity * d.gravity_scale * (lighter * dt);
        let water = &self.water;
        // Every point on its own: all cores.
        (&s.x[..], &mut s.v[..])
            .into_par_iter()
            .with_min_len(POINTS_PER_TASK)
            .for_each(|(x, v)| {
                let under = water.under(*x, d.spacing);
                if under <= 0.0 {
                    return;
                }
                let wet = water.field.at(*x);
                let flow = wet.velocity * wet.share;
                let rate = WATER_DRAG * under * dt;
                *v += lift * under;
                *v += (flow - *v) * (rate / (1.0 + rate));
            });
    }
}
