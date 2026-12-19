//! Whitewater: the spray, foam and bubbles a liquid makes where it
//! breaks, splashes and traps air. A simulation of its own that reads the
//! liquid's frames and never acts back on the liquid: it can be run
//! again over a cached liquid without simulating the liquid again.
//!
//! The method is Ihmsen et al. 2012, "Unified Spray, Foam and Bubbles for
//! Particle-Based Fluids", taken to the liquid's voxels and written
//! fresh. Every liquid voxel gets a trapped-air, a wave-crest and a speed
//! value (whitewater_field.rs), which say how many particles it makes a
//! second. Where a particle is says what it is: spray in the air, which
//! flies and falls; foam at the surface, which rides on the liquid and
//! goes after a while; a bubble under it, which rises and is dragged
//! along.
//!
//! Not there yet: whitewater doesn't meet bodies (spray falls through
//! them, and liquid beside a body counts as surface), and it has no part
//! in a `Simulation`, its cache or a cache file. All names are
//! provisional.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::flip::{FlipDesc, FlipFrame};
use crate::flip_seed::unit;
use crate::setup::Vec3;
use crate::whitewater_field::{LiquidField, Potentials};

/// A particle further than this out of the liquid, in voxels, is spray.
const SPRAY_FROM: f32 = -0.5;
/// A particle deeper than this in the liquid, in voxels, is a bubble.
const BUBBLE_FROM: f32 = 1.0;
/// Steps a frame: spray and bubbles cross a voxel in more than one.
const STEPS: u32 = 4;

/// What a whitewater particle is now. It changes as the particle moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WhitewaterKind {
    /// In the air: flies and falls.
    Spray,
    /// At the surface: rides on the liquid and goes after its lifetime.
    Foam,
    /// Under the surface: rises and is dragged along by the liquid.
    Bubble,
}

/// How a liquid makes whitewater.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhitewaterDesc {
    /// Particles a liquid voxel makes a second where it traps air, and at
    /// a wave crest, each at its full strength and the full speed.
    pub trapped_air_rate: f32,
    pub wave_crest_rate: f32,
    /// m/s: how hard the liquid has to run into itself for any trapped
    /// air, and for all of it.
    pub trapped_air_range: [f32; 2],
    /// How sharp a crest has to be for any whitewater, and for all of it
    /// (0 is flat, about 3 the edge of a thin sheet).
    pub wave_crest_range: [f32; 2],
    /// m/s: the liquid's speed below which it makes none, and from which
    /// it makes all.
    pub speed_range: [f32; 2],
    /// Seconds foam lasts, the shortest and the longest; slow liquid
    /// makes the short-lived kind.
    pub foam_lifetime: [f32; 2],
    /// How hard bubbles rise: times gravity, against it.
    pub buoyancy: f32,
    /// 1/s: how fast a bubble takes on the liquid's velocity.
    pub bubble_drag: f32,
    /// 1/s: how fast the air slows spray.
    pub spray_drag: f32,
    /// No more particles are made past this many.
    pub max_particles: u32,
    /// Tells this whitewater's random numbers from another's.
    pub seed: u64,
}

impl Default for WhitewaterDesc {
    /// Provisional values, set by eye on a dam break.
    fn default() -> Self {
        WhitewaterDesc {
            trapped_air_rate: 200.0,
            wave_crest_rate: 200.0,
            trapped_air_range: [4.0, 16.0],
            wave_crest_range: [0.5, 2.5],
            speed_range: [0.5, 3.0],
            foam_lifetime: [1.0, 4.0],
            buoyancy: 2.0,
            bubble_drag: 12.0,
            spray_drag: 0.1,
            max_particles: 2_000_000,
            seed: 0,
        }
    }
}

/// A liquid's whitewater at the end of one frame, in id order. It is the
/// whole state: the next frame is stepped from it and the liquid's frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WhitewaterFrame {
    pub ids: Vec<u64>,
    /// World space.
    pub positions: Vec<Vec3>,
    /// m/s.
    pub velocities: Vec<Vec3>,
    pub kinds: Vec<WhitewaterKind>,
    /// Seconds each particle still lasts as foam.
    pub lifetimes: Vec<f32>,
    /// The id the next new particle gets.
    pub next_id: u64,
}

impl WhitewaterFrame {
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// How many particles are of `kind`.
    pub fn count(&self, kind: WhitewaterKind) -> usize {
        self.kinds.iter().filter(|&&k| k == kind).count()
    }

    fn push(&mut self, position: Vec3, velocity: Vec3, kind: WhitewaterKind, lifetime: f32) {
        self.ids.push(self.next_id);
        self.next_id += 1;
        self.positions.push(position);
        self.velocities.push(velocity);
        self.kinds.push(kind);
        self.lifetimes.push(lifetime);
    }

    /// Keeps the particles `keep` holds true for, in order.
    fn retain(&mut self, keep: &[bool]) {
        fn of<T>(list: &mut Vec<T>, keep: &[bool]) {
            let mut at = 0;
            list.retain(|_| {
                at += 1;
                keep[at - 1]
            });
        }
        of(&mut self.ids, keep);
        of(&mut self.positions, keep);
        of(&mut self.velocities, keep);
        of(&mut self.kinds, keep);
        of(&mut self.lifetimes, keep);
    }
}

/// From 0 at `range[0]` to 1 at `range[1]` and past it (the paper's Φ).
fn ramp(value: f32, range: [f32; 2]) -> f32 {
    let [low, high] = range;
    if high <= low {
        return if value >= high { 1.0 } else { 0.0 };
    }
    ((value - low) / (high - low)).clamp(0.0, 1.0)
}

fn kind_at(depth: f32) -> WhitewaterKind {
    if depth < SPRAY_FROM {
        WhitewaterKind::Spray
    } else if depth < BUBBLE_FROM {
        WhitewaterKind::Foam
    } else {
        WhitewaterKind::Bubble
    }
}

/// The box whitewater lives in: the liquid's domain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WhitewaterDomain {
    /// The corners in world space.
    pub min: Vec3,
    pub max: Vec3,
    /// Which walls are closed, in the order −X, +X, −Y, +Y, −Z, +Z. Foam
    /// and bubbles stay inside a closed wall and are gone through an
    /// open one; spray is gone at either (it lands there).
    pub closed_walls: [bool; 6],
}

impl From<&FlipDesc> for WhitewaterDomain {
    fn from(liquid: &FlipDesc) -> Self {
        WhitewaterDomain {
            min: liquid.domain_min,
            max: liquid.domain_max,
            closed_walls: liquid.closed_walls,
        }
    }
}

impl WhitewaterDomain {
    /// Keeps a particle that moved in the box; false when it is gone.
    fn hold(&self, p: &mut Vec3, v: &mut Vec3, kind: WhitewaterKind) -> bool {
        for a in 0..3 {
            let (low, high) = (p[a] < self.min[a], p[a] > self.max[a]);
            if !low && !high {
                continue;
            }
            let wall = 2 * a + usize::from(high);
            if kind == WhitewaterKind::Spray || !self.closed_walls[wall] {
                return false;
            }
            p[a] = if low { self.min[a] } else { self.max[a] };
            // Not further into the wall.
            if (v[a] < 0.0) == low {
                v[a] = 0.0;
            }
        }
        true
    }
}

/// What a step needs beside the particles.
struct Around<'a> {
    desc: &'a WhitewaterDesc,
    field: Option<&'a LiquidField>,
    gravity: Vec3,
    domain: WhitewaterDomain,
}

impl Around<'_> {
    /// Moves one particle through `h` seconds; false when it is gone.
    fn step(
        &self,
        h: f32,
        p: &mut Vec3,
        v: &mut Vec3,
        kind: &mut WhitewaterKind,
        life: &mut f32,
    ) -> bool {
        let depth = self.field.map(|f| f.depth_at(*p));
        let carried = self.field.and_then(|f| f.velocity_at(*p));
        *kind = match (depth, carried) {
            (Some(depth), Some(_)) => kind_at(depth),
            _ => WhitewaterKind::Spray,
        };
        match (*kind, carried) {
            (WhitewaterKind::Foam, Some(liquid)) => {
                *v = liquid;
                *life -= h;
            }
            // Drag is taken at the end of the step: stable however big
            // the step, and plain arithmetic, the same on every machine.
            (WhitewaterKind::Bubble, Some(liquid)) => {
                let pull = self.desc.bubble_drag * h;
                *v = [0, 1, 2].map(|a| {
                    let risen = v[a] - self.desc.buoyancy * self.gravity[a] * h;
                    (risen + pull * liquid[a]) / (1.0 + pull)
                });
            }
            _ => {
                let slow = 1.0 + self.desc.spray_drag * h;
                *v = [0, 1, 2].map(|a| (v[a] + self.gravity[a] * h) / slow);
            }
        }
        for a in 0..3 {
            p[a] += v[a] * h;
        }
        *life > 0.0
            && p.iter().chain(v.iter()).all(|c| c.is_finite())
            && self.domain.hold(p, v, *kind)
    }

    /// Moves every particle through a frame of `dt` seconds and drops
    /// the ones that are gone.
    fn advect(&self, dt: f32, state: &mut WhitewaterFrame) {
        let h = dt / STEPS as f32;
        let keep: Vec<bool> = (
            &mut state.positions,
            &mut state.velocities,
            &mut state.kinds,
            &mut state.lifetimes,
        )
            .into_par_iter()
            .map(|(p, v, kind, life)| (0..STEPS).all(|_| self.step(h, p, v, kind, life)))
            .collect();
        if keep.iter().any(|&k| !k) {
            state.retain(&keep);
        }
    }

    /// How many particles liquid voxel `i` at `c` makes in `dt` seconds,
    /// before the part of one is rounded by chance, and how lively the
    /// liquid is there (0 to 1).
    fn made(&self, field: &LiquidField, i: usize, c: [usize; 3], dt: f32) -> (f32, f32) {
        let Potentials {
            trapped_air,
            wave_crest,
            speed,
        } = field.potentials(i, c);
        let d = self.desc;
        let lively = ramp(speed, d.speed_range);
        let rate = d.trapped_air_rate * ramp(trapped_air, d.trapped_air_range)
            + d.wave_crest_rate * ramp(wave_crest, d.wave_crest_range);
        (lively * rate * dt * field.fill(i), lively)
    }

    /// Makes the frame's new particles, voxel by voxel in order, until
    /// the most allowed is reached. `frame` tells this frame's random
    /// numbers from the others'.
    fn emit(&self, dt: f32, frame: u64, state: &mut WhitewaterFrame) {
        let Some(field) = self.field else {
            return;
        };
        let mut makers: Vec<(usize, [usize; 3], f32, f32)> = field
            .liquid_voxels()
            .filter_map(|(i, c)| {
                let (count, lively) = self.made(field, i, c, dt);
                (count > 0.0).then_some((i, c, count, lively))
            })
            .collect();
        makers.sort_unstable_by_key(|m| m.0);
        let most = self.desc.max_particles as usize;
        let dx = field.voxel_size();
        let [life_min, life_max] = self.desc.foam_lifetime;
        for (i, c, count, lively) in makers {
            let [x, y, z] = field.lattice_key(c);
            let chance = |n: u64, what: u64| unit(&[self.desc.seed, frame, x, y, z, n, what]);
            let whole = count.floor() as u64 + u64::from(chance(0, 0) < count.fract());
            let corner = field.corner(c);
            let liquid = field.velocity(i);
            for n in 1..=whole {
                if state.len() >= most {
                    return;
                }
                // Somewhere in the voxel, and along the liquid's way
                // through this frame, so a fast voxel leaves no rows.
                let along = chance(n, 4) * dt;
                let position =
                    [0, 1, 2].map(|a| corner[a] + chance(n, a as u64 + 1) * dx + liquid[a] * along);
                let lifetime = life_min + chance(n, 5) * lively * (life_max - life_min);
                let depth = field.depth_at(position);
                state.push(position, liquid, kind_at(depth), lifetime.max(1.0e-3));
            }
        }
    }
}

/// Steps `state` through one frame of `dt` seconds over the liquid frame
/// `liquid` (the frame the liquid has at the end of it): moves the
/// particles there are, then makes the new ones.
///
/// `domain` is the liquid's box and walls. `gravity` is the liquid's, in
/// m/s². `frame` is the frame's number: with `desc.seed` it makes the
/// run's random numbers, so the same frames give the same whitewater on
/// every machine.
pub fn whitewater_step(
    desc: &WhitewaterDesc,
    liquid: &FlipFrame,
    domain: WhitewaterDomain,
    gravity: Vec3,
    dt: f32,
    frame: i32,
    state: &mut WhitewaterFrame,
) {
    let field = LiquidField::new(liquid, [domain.min, domain.max]);
    let around = Around {
        desc,
        field: field.as_ref(),
        gravity,
        domain,
    };
    around.advect(dt, state);
    around.emit(dt, frame as u64, state);
}
