//! One material body's frame on the graphics card (stage 8,
//! `mpm_gpu.rs`): position-based bodies that no force reaches and that
//! carry no rest layers. The CPU poses the bodies each substep and finds
//! the grid nodes next to them; everything else runs on the card.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use super::{Lattice, MpmCollider, MpmRun, MpmWorld, Posed, TINY, array, surface_contact, vector};
use crate::mpm::{MpmFrame, MpmSolver};
use crate::mpm_gpu::{GpuJob, GpuParams, NodeContact, POINT_WORDS};
use crate::mpm_material::Law;
use crate::mpm_pb::Constants;
use crate::results::FrameState;
use parry3d::math::{Matrix, Vector};
use rapier3d::parry::bounding_volume::BoundingVolume;

impl MpmWorld {
    /// Steps `run` into the next frame on the graphics card. False (and
    /// `points` untouched) when it steps on the CPU.
    pub(super) fn step_on_gpu(
        &self,
        run: &MpmRun,
        points: &mut MpmFrame,
        before: &FrameState,
        now: &FrameState,
    ) -> bool {
        let Some(gpu) = &self.gpu else {
            return false;
        };
        let d = &run.desc;
        let MpmSolver::PositionBased { iterations } = d.solver else {
            return false;
        };
        if d.rest.is_some() || !self.forces.is_empty() || points.positions.is_empty() {
            return false;
        }
        let gravity = self.gravity * d.gravity_scale;
        let substeps = self.substeps(run, points, gravity);
        let dt = self.frame_seconds / substeps as f32;
        let dx = d.cell_size;
        let lattice = Lattice {
            dims: d.grid_dims(),
            origin: vector(d.domain_min),
            dx,
        };
        let mut posed = Vec::new();
        let contacts: Vec<Vec<NodeContact>> = (0..substeps)
            .map(|k| {
                posed.clear();
                if d.collide {
                    let t = (k + 1) as f32 / substeps as f32;
                    self.pose_colliders(before, now, t, &mut posed);
                }
                self.node_contacts(&lattice, &posed, dt)
            })
            .collect();
        let Ok(dims) = lattice
            .dims
            .map(u32::try_from)
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
        else {
            return false;
        };
        let (law, law_a, law_b) = law_numbers(&run.law);
        let job = GpuJob {
            params: GpuParams {
                dims: [dims[0], dims[1], dims[2]],
                origin: d.domain_min,
                dx,
                share: run.volume / (dx * dx * dx),
                law,
                friction: d.friction,
                viscous: Constants::new(&run.law, d.density, dt, dx).viscous,
                gravity: array(gravity * (dt * dt / dx)),
                law_a,
                law_b,
            },
            substeps,
            iterations,
            points: &pack(points, dt, dx),
            contacts: &contacts,
        };
        let Some(words) = gpu.step_frame(&job) else {
            return false;
        };
        unpack(&words, points, &run.law, dt, dx);
        self.used_gpu.store(true, Ordering::Relaxed);
        true
    }

    /// The card's path, when it stepped any frame.
    pub fn compute_path(&self) -> Option<crate::solver::ComputePath> {
        let gpu = self.gpu.as_ref()?;
        self.used_gpu.load(Ordering::Relaxed).then(|| gpu.path())
    }

    /// The grid nodes inside (or in the contact band of) the posed bodies,
    /// in node order, each with up to two bodies' normals and surface
    /// displacements over `dt`, in cells, the same nodes and normals the
    /// CPU path's `collide_node` finds.
    fn node_contacts(&self, lattice: &Lattice, posed: &[Posed], dt: f32) -> Vec<NodeContact> {
        let mut found: BTreeMap<u32, (NodeContact, usize)> = BTreeMap::new();
        for p in posed {
            let collider = &self.colliders[p.collider];
            let aabb = p.aabb.loosened(GAP_CELLS * lattice.dx);
            let first = (aabb.mins - lattice.origin) / lattice.dx;
            let last = (aabb.maxs - lattice.origin) / lattice.dx;
            let range = |a: usize| {
                let top = lattice.dims[a] as f32 - 1.0;
                let lo = first[a].ceil().clamp(0.0, top) as usize;
                let hi = last[a].floor().clamp(-1.0, top);
                (hi >= lo as f32).then_some(lo..=hi as usize)
            };
            let (Some(xs), Some(ys), Some(zs)) = (range(0), range(1), range(2)) else {
                continue;
            };
            for k in zs {
                for j in ys.clone() {
                    for i in xs.clone() {
                        let at = lattice.position(i, j, k);
                        let Some((normal, gap)) = node_gap(lattice, at, p, collider) else {
                            continue;
                        };
                        let node = ((k * lattice.dims[1] + j) * lattice.dims[0] + i) as u32;
                        let surface = p.velocity_at(at) * (dt / lattice.dx);
                        let (c, used) = found.entry(node).or_insert((
                            NodeContact {
                                node,
                                ..Default::default()
                            },
                            0,
                        ));
                        if *used < 2 {
                            c.normals[*used] = array(normal);
                            c.gaps[*used] = gap / lattice.dx;
                            c.surface[*used] = array(surface);
                            *used += 1;
                        }
                    }
                }
            }
        }
        found.into_values().map(|(c, _)| c).collect()
    }
}

/// How far in front of a body (in cells) a node still counts as next to
/// it on the card. The card has no way to push points back out of a
/// body, so nodes this close may close the gap but not cross it.
const GAP_CELLS: f32 = 1.0;

/// The outward normal of posed collider `p` at node `at` and the node's
/// signed distance from its surface (negative inside), for a node inside
/// it or up to `GAP_CELLS` in front of it.
fn node_gap(
    lattice: &Lattice,
    at: Vector,
    p: &Posed,
    collider: &MpmCollider,
) -> Option<(Vector, f32)> {
    let dx = lattice.dx;
    if !p.aabb.loosened(GAP_CELLS * dx).contains_local_point(at) {
        return None;
    }
    if collider.thin {
        return surface_contact(collider, &p.pose, at, dx, GAP_CELLS);
    }
    let proj = collider.shape.project_point(&p.pose, at, false);
    let offset = proj.point - at;
    let distance = offset.length();
    if distance <= TINY {
        return None;
    }
    if proj.is_inside {
        Some((offset / distance, -distance))
    } else {
        (distance <= GAP_CELLS * dx).then(|| (-offset / distance, distance))
    }
}

/// The shader's law number and its two values.
fn law_numbers(law: &Law) -> (u32, f32, f32) {
    match *law {
        Law::Liquid { .. } => (0, 0.0, 0.0),
        Law::Snow {
            compression,
            stretch,
            ..
        } => (1, compression, stretch),
        Law::DruckerPrager {
            alpha, cohesion, ..
        } => (2, alpha, cohesion),
    }
}

/// The points as the card keeps them: position, displacement in cells,
/// deformation displacement, deformation and plastic number.
fn pack(p: &MpmFrame, dt: f32, dx: f32) -> Vec<f32> {
    let n = p.positions.len();
    let mut words = vec![0.0; n * POINT_WORDS];
    for (i, row) in words
        .as_chunks_mut::<POINT_WORDS>()
        .0
        .iter_mut()
        .enumerate()
    {
        let d = vector(p.velocities[i]) * (dt / dx);
        let dd = Matrix::from_cols_array(&p.affine[i]) * dt;
        let f = p
            .deformation
            .get(i)
            .map_or(Matrix::IDENTITY, Matrix::from_cols_array);
        row[0..3].copy_from_slice(&p.positions[i]);
        row[3..6].copy_from_slice(&d.to_array());
        row[6..15].copy_from_slice(&dd.to_cols_array());
        row[15..24].copy_from_slice(&f.to_cols_array());
        row[24] = p.plastic[i];
    }
    words
}

/// Back from the card into the frame, velocities and velocity gradients
/// again.
fn unpack(words: &[f32], p: &mut MpmFrame, law: &Law, dt: f32, dx: f32) {
    let keeps = law.keeps_deformation();
    for (i, row) in words.as_chunks::<POINT_WORDS>().0.iter().enumerate() {
        let d = Vector::new(row[3], row[4], row[5]);
        let dd = Matrix::from_cols_slice(&row[6..15]);
        p.positions[i] = [row[0], row[1], row[2]];
        p.velocities[i] = array(d * (dx / dt));
        p.affine[i] = (dd / dt).to_cols_array();
        if keeps {
            p.deformation[i] = Matrix::from_cols_slice(&row[15..24]).to_cols_array();
        }
        p.plastic[i] = row[24];
    }
}
