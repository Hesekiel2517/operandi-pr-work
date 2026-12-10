//! Stepping the FLIP liquid (stage 10). [`crate::Simulation`] runs it
//! after the smoke each frame, against the rigid bodies of the frame
//! before and now (blended per step, so moving bodies push the liquid).
//!
//! Each step, after Zhu and Bridson 2005 and Bridson's "Fluid Simulation
//! for Computer Graphics" (2nd ed., chapters on FLIP and liquids):
//!
//! 1. emitters add particles (`flip_seed.rs`);
//! 2. voxels whose centres are inside a body turn solid, with the body's
//!    velocity (as for smoke);
//! 3. the particles' velocity goes onto the MAC grid and voxels holding a
//!    particle are liquid (`flip_grid.rs`); a copy is kept;
//! 4. gravity and the setup's forces change the velocity;
//! 5. the pressure projection makes the liquid incompressible, with zero
//!    pressure in the air (the free surface) and the bodies' velocity at
//!    their faces (`smoke_pressure.rs`, MIC(0) conjugate gradients);
//! 6. the new velocity is extended into the air again;
//! 7. each particle takes the grid's change since the copy (FLIP) blended
//!    with the grid's velocity (PIC) by `flip_ratio`, or with APIC the
//!    grid's velocity and its gradient (`flip_apic.rs`), and moves through
//!    the grid velocity with a midpoint (RK2) step;
//! 8. particles inside a body are pushed out to its surface, losing their
//!    velocity into it (and along it, for no-slip); closed walls hold them
//!    and open walls let them go.
//!
//! The particles are the whole state, so a frame's particles are all a
//! resume needs. One thread where order matters, fixed blocks elsewhere:
//! the same input gives the same bits.

use rapier3d::math::Vector;

use crate::error::{PhysicsError, Result};
use crate::flip::{FlipDesc, FlipFrame, FlipTransfer, MAX_FLIP_SUBSTEPS};
use crate::flip_apic::{affine_at, to_grid_affine};
use crate::flip_grid::{
    Faces, centre_velocities, extrapolate, grid_point, liquid_cells, liquid_faces, to_grid,
    velocity_at,
};
use crate::flip_seed::{PlacedCollider, StepTime, emit, fill};
use crate::forces::{ForceField, Probe};
use crate::particle_world::blend;
use crate::rest::{self, RestLayers};
use crate::results::FrameState;
use crate::setup::{BodyId, IDENTITY_QUAT, SimSetup};
use crate::shape_cache::ShapeCache;
use crate::smoke_advect::{Dims, par_map};
use crate::smoke_pressure::{Boundary, enforce, for_each_face, project};
use crate::smoke_world::{SmokeCollider, Solids, array, body_colliders, mark_solids, vector};

/// kg/m³: a force in newtons acts on a voxel's worth of water.
const WATER_DENSITY: f32 = 1000.0;
/// How far out of a body, in voxels, a pushed-out particle lands.
const SURFACE_MARGIN: f32 = 0.01;
/// How far inside a closed wall, in voxels, particles are held.
const WALL_MARGIN: f32 = 1.0e-3;

/// A domain and its grid.
pub(crate) struct FlipRun {
    pub desc: FlipDesc,
    pub d: Dims,
    /// m/s², the setup's gravity times the domain's scale.
    gravity: [f32; 3],
}

pub(crate) struct FlipWorld {
    pub(crate) runs: Vec<FlipRun>,
    colliders: Vec<SmokeCollider>,
    forces: ForceField,
    frame_seconds: f32,
    frame_start: i32,
    seed: u64,
}

/// The bodies and the moment of one step.
pub(crate) struct Moment<'a> {
    pub before: &'a FrameState,
    pub now: &'a FrameState,
    pub frame: i32,
    /// How far through the frame the step ends, and its length in seconds.
    pub t: f32,
    pub h: f32,
}

impl FlipWorld {
    /// `None` when the setup has no liquid.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<Option<FlipWorld>> {
        if setup.flips.is_empty() {
            return Ok(None);
        }
        let mut descs = setup.flips.clone();
        descs.sort_by_key(|f| f.id);
        let s = &setup.settings;
        let runs = descs
            .into_iter()
            .map(|desc| {
                let n = desc.dims().ok_or_else(|| {
                    PhysicsError::InvalidSetup(format!("liquid {} has a bad grid", desc.id.0))
                })?;
                let d = Dims {
                    n,
                    dx: desc.voxel_size,
                    origin: desc.domain_min,
                };
                let gravity = s.gravity.map(|g| g * desc.gravity_scale);
                Ok(FlipRun { desc, d, gravity })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(FlipWorld {
            runs,
            colliders: body_colliders(setup, shapes),
            forces: ForceField::new(
                &setup.forces,
                &[],
                s.frame_rate.frame_seconds(),
                s.frame_start,
            ),
            frame_seconds: s.frame_rate.frame_seconds() as f32,
            frame_start: s.frame_start,
            seed: s.seed,
        }))
    }

    /// Every domain's starting liquid, outside the bodies of `bodies`.
    pub fn start(&self, bodies: &FrameState) -> Vec<FlipFrame> {
        self.runs
            .iter()
            .map(|run| {
                let placed = if run.desc.collide {
                    self.placed(bodies, bodies, 1.0)
                } else {
                    Vec::new()
                };
                let mut particles = fill(&run.desc, &run.d, self.seed, &placed);
                if let Some(settings) = &run.desc.rest {
                    for i in 0..particles.len() {
                        let p = particles.positions[i];
                        rest::start(
                            settings,
                            p,
                            &mut particles.rest,
                            &mut particles.rest_distortion,
                        );
                    }
                }
                particles
            })
            .collect()
    }

    /// The colliders where their bodies are `t` through the step from
    /// `before` to `now`.
    fn placed<'a>(
        &'a self,
        before: &FrameState,
        now: &FrameState,
        t: f32,
    ) -> Vec<PlacedCollider<'a>> {
        self.colliders
            .iter()
            .filter_map(|c| {
                let b = now.body(c.body)?;
                let a = before.body(c.body).unwrap_or(b);
                let body_pose = blend(a, b, t);
                let pose = body_pose * c.offset;
                Some(PlacedCollider {
                    collider: c,
                    aabb: c.shape.compute_aabb(&pose),
                    pose,
                    centre: body_pose.translation,
                    linear: vector(b.velocity.linear),
                    angular: vector(b.velocity.angular),
                })
            })
            .collect()
    }

    /// Steps every domain from the frame before into `frame`.
    pub fn step(&self, state: &mut [FlipFrame], before: &FrameState, now: &FrameState, frame: i32) {
        for (run, particles) in self.runs.iter().zip(state.iter_mut()) {
            self.step_run(run, particles, before, now, frame);
        }
    }

    fn step_run(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        before: &FrameState,
        now: &FrameState,
        frame: i32,
    ) {
        let d = &run.d;
        let steps = self.steps_for(run, particles);
        let h = self.frame_seconds / steps as f32;
        let mut solids = Solids {
            solid: vec![false; d.cells()],
            velocity: vec![[0.0; 3]; d.cells()],
        };
        let collide = run.desc.collide && !self.colliders.is_empty();
        for k in 0..steps {
            let t = (k + 1) as f32 / steps as f32;
            let time = StepTime {
                frame,
                frame_start: self.frame_start,
                frame_seconds: f64::from(self.frame_seconds),
                t0: k as f32 / steps as f32,
                t1: t,
            };
            emit(&run.desc, self.seed, &time, particles);
            if collide {
                mark_solids(&self.colliders, d, before, now, t, &mut solids);
            }
            let moment = Moment {
                before,
                now,
                frame,
                t,
                h,
            };
            self.substep(run, particles, &solids, &moment);
        }
    }

    /// Steps for this frame: at least the domain's substeps, more when the
    /// fastest particle (plus a frame of gravity) would cross more than
    /// `cfl` voxels in one.
    fn steps_for(&self, run: &FlipRun, particles: &FlipFrame) -> u32 {
        let desc = &run.desc;
        if desc.cfl <= 0.0 {
            return desc.substeps;
        }
        let fastest = particles
            .velocities
            .iter()
            .fold(0.0f32, |m, v| m.max(length(*v)));
        let speed = fastest + length(run.gravity) * self.frame_seconds;
        let needed = (speed * self.frame_seconds / (desc.cfl * run.d.dx)).ceil();
        if !needed.is_finite() {
            return MAX_FLIP_SUBSTEPS;
        }
        (needed as u32).clamp(desc.substeps, MAX_FLIP_SUBSTEPS)
    }

    /// One step of `m.h` seconds. Returns the projected grid velocity and
    /// the liquid voxels (for tests).
    pub(crate) fn substep(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        solids: &Solids,
        m: &Moment,
    ) -> (Faces, Vec<bool>) {
        let d = &run.d;
        let fastest = particles
            .velocities
            .iter()
            .fold(0.0f32, |s, v| s.max(length(*v)));
        let reach = fastest * m.h / d.dx;
        let layers = if reach.is_finite() {
            (reach.ceil() as u32).clamp(1, 2 * MAX_FLIP_SUBSTEPS) + 2
        } else {
            2
        };
        let apic = run.desc.transfer == FlipTransfer::Apic;
        let transfer = if apic {
            particles.affine.resize(particles.len(), [0.0; 9]);
            to_grid_affine(
                d,
                &particles.positions,
                &particles.velocities,
                &particles.affine,
            )
        } else {
            particles.affine.clear();
            to_grid(d, &particles.positions, &particles.velocities)
        };
        let liquid = liquid_cells(d, &particles.positions, &solids.solid);
        // Every face a particle samples got some of that particle's own
        // weight, so the old velocity needs no extending: faces nothing
        // reached are just zeroed.
        let mut old = transfer.vel;
        let mut old_known = transfer.known;
        extrapolate(d, &mut old, &mut old_known, 0);
        let mut vel = old.clone();
        for (axis, field) in vel.iter_mut().enumerate() {
            let dv = run.gravity[axis] * m.h;
            if dv != 0.0 {
                field.iter_mut().for_each(|v| *v += dv);
            }
        }
        if !self.forces.is_empty() {
            self.add_field_forces(run, &mut vel, &liquid, m);
        }
        let boundary = Boundary {
            solid: &solids.solid,
            solid_velocity: &solids.velocity,
            closed: run.desc.closed_walls,
            liquid: Some(&liquid),
        };
        {
            let [u, v, w] = &mut vel;
            project(
                d,
                [u, v, w],
                &boundary,
                run.desc.pressure_iterations,
                run.desc.pressure_tolerance,
            );
        }
        let mut known = liquid_faces(d, &liquid);
        extrapolate(d, &mut vel, &mut known, layers);
        {
            let [u, v, w] = &mut vel;
            enforce(d, [u, v, w], &boundary);
        }
        let placed = if run.desc.collide {
            self.placed(m.before, m.now, m.t)
        } else {
            Vec::new()
        };
        self.move_particles(run, particles, &vel, &old, &placed, m.h);
        if let Some(settings) = &run.desc.rest {
            advance_rest(d, settings, particles, &vel, m.h);
        }
        (vel, liquid)
    }

    /// Grid to particle (FLIP/PIC), advection, bodies and walls.
    fn move_particles(
        &self,
        run: &FlipRun,
        particles: &mut FlipFrame,
        vel: &Faces,
        old: &Faces,
        placed: &[PlacedCollider],
        h: f32,
    ) {
        let d = &run.d;
        let desc = &run.desc;
        let ratio = desc.flip_ratio;
        let apic = desc.transfer == FlipTransfer::Apic;
        let moved = par_map(particles.len(), |i| {
            let p = particles.positions[i];
            let v = particles.velocities[i];
            let g = grid_point(d, p);
            let pic = velocity_at(d, vel, g);
            let (mut v, affine) = if apic {
                (pic, Some(affine_at(d, vel, g)))
            } else {
                let before = velocity_at(d, old, g);
                let blended =
                    [0, 1, 2].map(|a| ratio * (v[a] + pic[a] - before[a]) + (1.0 - ratio) * pic[a]);
                (blended, None)
            };
            let k1 = pic;
            let mid = [0, 1, 2].map(|a| p[a] + 0.5 * h * k1[a]);
            let k2 = velocity_at(d, vel, grid_point(d, mid));
            let mut p = [0, 1, 2].map(|a| p[a] + h * k2[a]);
            for body in placed {
                push_out(body, desc.no_slip, d.dx, &mut p, &mut v);
            }
            let keep = hold_in(d, desc.closed_walls, &mut p, &mut v)
                && p.iter().chain(&v).all(|x| x.is_finite());
            (p, v, affine, keep)
        });
        let mut keep = Vec::with_capacity(moved.len());
        for (i, (p, v, affine, k)) in moved.into_iter().enumerate() {
            particles.positions[i] = p;
            particles.velocities[i] = v;
            if let Some(c) = affine {
                particles.affine[i] = c;
            }
            keep.push(k);
        }
        if keep.iter().any(|k| !k) {
            particles.retain(&keep);
        }
    }

    /// The setup's force fields on each liquid voxel's water; each face
    /// gets the mean of the liquid voxels on either side.
    fn add_field_forces(&self, run: &FlipRun, vel: &mut Faces, liquid: &[bool], m: &Moment) {
        let d = &run.d;
        let centres = centre_velocities(d, vel);
        let mass = WATER_DENSITY * d.dx * d.dx * d.dx;
        let mut cells = Vec::new();
        let mut probes = Vec::new();
        for k in 0..d.n[2] {
            for j in 0..d.n[1] {
                for i in 0..d.n[0] {
                    let c = d.cell(i, j, k);
                    if !liquid[c] {
                        continue;
                    }
                    let p = d.cell_centre(i, j, k);
                    cells.push(c);
                    probes.push(Probe {
                        id: BodyId(run.desc.id.0),
                        com: p,
                        origin: p,
                        rotation: IDENTITY_QUAT,
                        linear: centres[c],
                        angular: [0.0; 3],
                        mass,
                    });
                }
            }
        }
        let pushes = self.forces.pushes_on_points(&probes, m.frame, m.t, m.h);
        let mut dv = vec![[0.0f32; 3]; d.cells()];
        for (&c, push) in cells.iter().zip(&pushes) {
            dv[c] = push.linear;
        }
        for (axis, field) in vel.iter_mut().enumerate() {
            for_each_face(d, axis, |face, lower, upper| {
                let (sum, count) = [lower, upper]
                    .into_iter()
                    .flatten()
                    .filter(|&c| liquid[c])
                    .fold((0.0, 0.0), |(s, n), c| (s + dv[c][axis], n + 1.0));
                if count > 0.0 {
                    field[face] += sum / count;
                }
            });
        }
    }
}

/// Rest layers for particles that have none yet (new ones, or all when
/// the layer count changed), then one step of every particle's layers
/// with the grid's velocity gradient where it now is (`rest.rs`).
fn advance_rest(d: &Dims, settings: &RestLayers, particles: &mut FlipFrame, vel: &Faces, h: f32) {
    let layers = settings.layers as usize;
    let have = particles.rest.len();
    if !have.is_multiple_of(layers) || have / layers > particles.len() {
        particles.rest.clear();
        particles.rest_distortion.clear();
    }
    for i in particles.rest.len() / layers..particles.len() {
        let p = particles.positions[i];
        rest::start(
            settings,
            p,
            &mut particles.rest,
            &mut particles.rest_distortion,
        );
    }
    let gradients = par_map(particles.len(), |i| {
        affine_at(d, vel, grid_point(d, particles.positions[i]))
    });
    for (i, c) in gradients.iter().enumerate() {
        let span = i * layers..(i + 1) * layers;
        rest::advance(
            settings,
            &mut particles.rest[span.clone()],
            &mut particles.rest_distortion[span],
            particles.positions[i],
            c,
            h,
        );
    }
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Moves a particle inside a body out to its surface and takes away its
/// velocity into the body (relative to the body's own), and along it too
/// for no-slip.
fn push_out(body: &PlacedCollider, no_slip: bool, dx: f32, p: &mut [f32; 3], v: &mut [f32; 3]) {
    let (lo, hi) = (body.aabb.mins, body.aabb.maxs);
    let x = vector(*p);
    if x.x < lo.x || x.y < lo.y || x.z < lo.z || x.x > hi.x || x.y > hi.y || x.z > hi.z {
        return;
    }
    let proj = body.collider.shape.project_point(&body.pose, x, false);
    if !proj.is_inside {
        return;
    }
    let out = proj.point - x;
    let depth = out.length();
    if depth <= f32::EPSILON {
        return;
    }
    let normal = out / depth;
    *p = array(proj.point + normal * (SURFACE_MARGIN * dx));
    let body_v: Vector = body.linear + body.angular.cross(x - body.centre);
    let mut rel = vector(*v) - body_v;
    let into = rel.dot(normal);
    if into < 0.0 {
        rel -= normal * into;
    }
    if no_slip {
        rel = normal * rel.dot(normal).max(0.0);
    }
    *v = array(body_v + rel);
}

/// Holds a particle inside the closed walls (no velocity out through
/// them); `false` when it left through an open one.
fn hold_in(d: &Dims, closed: [bool; 6], p: &mut [f32; 3], v: &mut [f32; 3]) -> bool {
    for a in 0..3 {
        let lo = d.origin[a];
        let hi = d.origin[a] + d.n[a] as f32 * d.dx;
        let margin = WALL_MARGIN * d.dx;
        if p[a] < lo + margin {
            if !closed[2 * a] {
                if p[a] < lo {
                    return false;
                }
            } else {
                p[a] = lo + margin;
                v[a] = v[a].max(0.0);
            }
        }
        if p[a] > hi - margin {
            if !closed[2 * a + 1] {
                if p[a] > hi {
                    return false;
                }
            } else {
                p[a] = hi - margin;
                v[a] = v[a].min(0.0);
            }
        }
    }
    true
}
