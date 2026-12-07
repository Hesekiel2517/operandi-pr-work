//! The stage 0-1 rigid-body solver, on Rapier (Apache-2.0).
//!
//! Stage 0 shapes: box, sphere, capsule. Bodies: dynamic, kinematic (held
//! at its start pose, or following a [`KinematicTrack`] with the substeps
//! filled in), static. Rapier runs with `enhanced-determinism` and no
//! threads, bodies go in in `BodyId` order, and a snapshot is Rapier's whole
//! serialised world, so a restored run carries on exactly.

use rapier3d::math::{Pose as RPose, Rotation, Vector};
use rapier3d::prelude::{
    Collider, ColliderBuilder, Group, InteractionGroups, InteractionTestMode, PairContacts,
    PhysicsWorld, RigidBodyBuilder, RigidBodyHandle, SharedShape,
};

use crate::error::{PhysicsError, Result};
use crate::forces::{ForceField, Probe, WAKE_ACCELERATION};
use crate::rapier_joints::{JointSlot, WORLD_ANCHOR, break_overloaded, broken, insert_joints};
use crate::results::{BodyState, Contact, FrameState};
use crate::setup::{
    BodyDesc, BodyId, BodyKind, ColliderDesc, ColliderShape, KinematicTrack, MassSpec, Pose,
    SimSetup, Vec3, Velocity,
};
use crate::shape_cache::ShapeCache;
use crate::solver::{SolvedFrame, Solver};

/// One body as the solver keeps it.
struct BodySlot {
    id: BodyId,
    handle: RigidBodyHandle,
    /// The track it follows, if it is kinematic and animated.
    track: Option<KinematicTrack>,
}

pub struct RapierSolver {
    world: PhysicsWorld,
    /// In `BodyId` order.
    bodies: Vec<BodySlot>,
    /// Constraints, in id order (rapier_joints.rs).
    joints: Vec<JointSlot>,
    /// The fixed body joints to the world hang on, if any.
    anchor: Option<RigidBodyHandle>,
    /// Forces and goals (forces.rs).
    field: ForceField,
    substeps: u32,
}

impl RapierSolver {
    /// Mesh shapes come from `shapes` when an earlier start built them;
    /// afterwards it holds exactly this setup's mesh shapes.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Result<RapierSolver> {
        setup.validate()?;
        let setup = setup.clone().normalized();
        let s = &setup.settings;
        let mut world = PhysicsWorld::new();
        world.gravity = vector(s.gravity);
        world.integration_parameters.dt =
            (s.frame_rate.frame_seconds() / f64::from(s.substeps)) as f32;
        world.integration_parameters.num_solver_iterations = s.iterations as usize;

        let mut bodies = Vec::with_capacity(setup.bodies.len());
        // Colliders are sorted by body, like the bodies: walk both at once.
        let mut colliders = setup.colliders.iter().peekable();
        for desc in &setup.bodies {
            let handle = world.insert_body(body_builder(desc));
            let mut own = Vec::new();
            while let Some(c) = colliders.next_if(|c| c.body == desc.id) {
                own.push(build_collider(c, shapes)?);
            }
            set_masses(&mut own, desc.mass);
            for collider in own {
                world.insert_collider(collider, Some(handle));
            }
            let track = setup
                .kinematic_tracks
                .iter()
                .find(|t| t.body == desc.id)
                .cloned();
            bodies.push(BodySlot {
                id: desc.id,
                handle,
                track,
            });
        }
        shapes.retain_only(setup.colliders.iter().map(|c| &c.shape));
        let handles: Vec<(BodyId, RigidBodyHandle, Pose)> = setup
            .bodies
            .iter()
            .zip(&bodies)
            .map(|(desc, slot)| (desc.id, slot.handle, desc.start_pose))
            .collect();
        let (joints, anchor) = insert_joints(&mut world, &setup.constraints, |id| {
            handles
                .binary_search_by_key(&id, |h| h.0)
                .ok()
                .map(|i| (handles[i].1, handles[i].2))
        });
        Ok(RapierSolver {
            world,
            bodies,
            joints,
            anchor,
            field: ForceField::new(
                &setup.forces,
                &setup.goals,
                s.frame_rate.frame_seconds(),
                s.frame_start,
            ),
            substeps: s.substeps,
        })
    }

    /// Sets the kinematic targets for one substep of the step to `frame`.
    fn drive_kinematics(&mut self, frame: i32, substep: u32) {
        let t = (substep + 1) as f32 / self.substeps as f32;
        for slot in &self.bodies {
            let Some(track) = &slot.track else { continue };
            let (Some(from), Some(to)) = (track.pose_at(frame - 1), track.pose_at(frame)) else {
                continue;
            };
            let target = interpolate(from, to, t);
            if let Some(body) = self.world.bodies.get_mut(slot.handle) {
                body.set_next_kinematic_position(rapier_pose(target));
            }
        }
    }

    /// Changes the velocity of every body a force or goal reaches, for one
    /// substep of the step to `frame` (forces.rs).
    fn apply_forces(&mut self, frame: i32, substep: u32) {
        if self.field.is_empty() {
            return;
        }
        let h = self.world.integration_parameters.dt;
        let mut slots = Vec::new();
        let mut probes = Vec::new();
        for slot in &self.bodies {
            let Some(body) = self.world.bodies.get(slot.handle) else {
                continue;
            };
            if !body.is_dynamic() {
                continue;
            }
            let q = body.position().rotation;
            slots.push(slot.handle);
            probes.push(Probe {
                id: slot.id,
                com: array(body.center_of_mass()),
                origin: array(body.position().translation),
                rotation: [q.x, q.y, q.z, q.w],
                linear: array(body.linvel()),
                angular: array(body.angvel()),
                mass: body.mass().max(f32::MIN_POSITIVE),
            });
        }
        let t = (substep + 1) as f32 / self.substeps as f32;
        let pushes = self.field.pushes(&probes, frame, t, h);
        for (handle, push) in slots.into_iter().zip(pushes) {
            let Some(body) = self.world.bodies.get_mut(handle) else {
                continue;
            };
            if push.is_zero() || (body.is_sleeping() && push.strength(h) < WAKE_ACCELERATION) {
                continue;
            }
            let linvel = body.linvel() + vector(push.linear);
            let angvel = body.angvel() + vector(push.angular);
            body.set_linvel(linvel, true);
            body.set_angvel(angvel, true);
        }
    }

    fn frame_state(&self, frame: i32) -> FrameState {
        let bodies = self
            .bodies
            .iter()
            .filter_map(|slot| {
                let body = self.world.bodies.get(slot.handle)?;
                Some(BodyState {
                    id: slot.id,
                    pose: our_pose(body.position()),
                    velocity: Velocity {
                        linear: array(body.linvel()),
                        angular: array(body.angvel()),
                    },
                    asleep: body.is_sleeping(),
                })
            })
            .collect();
        FrameState {
            frame,
            bodies,
            broken: broken(&self.world, &self.joints),
            particles: Vec::new(),
            cloths: Vec::new(),
        }
    }

    /// The deepest point of every touching pair, sorted by body pair.
    fn contacts(&self) -> Vec<Contact> {
        let mut contacts = Vec::new();
        for pair in self.world.contact_pairs() {
            if !matches!(pair.contacts, PairContacts::Rigid(_)) || !pair.has_any_active_contact() {
                continue;
            }
            let (Some(c1), Some(c2)) = (
                self.world.colliders.get(pair.collider1),
                self.world.colliders.get(pair.collider2),
            ) else {
                continue;
            };
            let (Some(b1), Some(b2)) = (self.body_id(c1.parent()), self.body_id(c2.parent()))
            else {
                continue;
            };
            let Some((manifold, contact)) = pair.find_deepest_contact() else {
                continue;
            };
            let point = c1.position().transform_point(contact.local_p1);
            let mut normal = array(manifold.data.normal);
            let mut bodies = [b1, b2];
            if b2 < b1 {
                bodies.swap(0, 1);
                normal = normal.map(|n| -n);
            }
            contacts.push(Contact {
                bodies,
                point: array(point),
                normal,
                impulse: pair.total_impulse_magnitude(),
            });
        }
        contacts.sort_by_key(|c| c.bodies);
        contacts
    }

    fn body_id(&self, handle: Option<RigidBodyHandle>) -> Option<BodyId> {
        let body = self.world.bodies.get(handle?)?;
        Some(BodyId(body.user_data as u64))
    }
}

impl Solver for RapierSolver {
    fn name(&self) -> &'static str {
        "rapier"
    }

    fn step_frame(&mut self, frame: i32) -> Result<SolvedFrame> {
        for substep in 0..self.substeps {
            self.drive_kinematics(frame, substep);
            self.apply_forces(frame, substep);
            self.world.step();
            break_overloaded(&mut self.world, &self.joints);
        }
        Ok(self.current(frame))
    }

    fn current(&self, frame: i32) -> SolvedFrame {
        SolvedFrame {
            state: self.frame_state(frame),
            contacts: self.contacts(),
        }
    }

    fn set_hook(&mut self, hook: Option<std::sync::Arc<dyn crate::hooks::StepHook>>) {
        self.field.set_hook(hook);
    }

    fn snapshot(&self) -> Result<Vec<u8>> {
        postcard::to_stdvec(&self.world).map_err(|e| PhysicsError::Solver(format!("snapshot: {e}")))
    }

    fn restore(&mut self, snapshot: &[u8]) -> Result<()> {
        let world: PhysicsWorld = postcard::from_bytes(snapshot)
            .map_err(|e| PhysicsError::Solver(format!("restore: {e}")))?;
        let same_bodies = self.bodies.iter().all(|slot| {
            world
                .bodies
                .get(slot.handle)
                .is_some_and(|b| b.user_data as u64 == slot.id.0)
        });
        let bodies = self.bodies.len() + usize::from(self.anchor.is_some());
        let same_anchor = self.anchor.is_none_or(|a| {
            world
                .bodies
                .get(a)
                .is_some_and(|b| b.user_data == WORLD_ANCHOR)
        });
        if !same_bodies || !same_anchor || world.bodies.len() != bodies {
            return Err(PhysicsError::Solver(
                "restore: the snapshot is of other bodies".into(),
            ));
        }
        self.world = world;
        Ok(())
    }
}

fn body_builder(desc: &BodyDesc) -> RigidBodyBuilder {
    let builder = match desc.kind {
        BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
        BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        BodyKind::Static => RigidBodyBuilder::fixed(),
    };
    let builder = builder
        .pose(rapier_pose(desc.start_pose))
        .user_data(u128::from(desc.id.0))
        .can_sleep(desc.may_sleep);
    if desc.kind == BodyKind::Dynamic {
        builder
            .linvel(vector(desc.start_velocity.linear))
            .angvel(vector(desc.start_velocity.angular))
    } else {
        builder
    }
}

/// Smaller than this a hull or decomposition counts as flat, m³.
pub(crate) const MIN_VOLUME: f32 = 1.0e-9;

/// One collider with its shape and material; its mass comes after.
fn build_collider(desc: &ColliderDesc, shapes: &mut ShapeCache) -> Result<Collider> {
    let no_volume = || {
        PhysicsError::InvalidSetup(format!(
            "a collider of body {} has no volume (its points lie in a plane or a line)",
            desc.body.0
        ))
    };
    let shape = shapes
        .get_or_build(&desc.shape, || shared_shape(&desc.shape))
        .ok_or_else(no_volume)?;
    let builder = ColliderBuilder::new(shape);
    let groups = InteractionGroups::new(
        Group::from_bits_retain(desc.group.member),
        Group::from_bits_retain(desc.group.filter),
        InteractionTestMode::And,
    );
    let collider = builder
        .position(rapier_pose(desc.offset))
        .friction(desc.friction)
        .restitution(desc.restitution)
        .contact_skin(desc.margin)
        .collision_groups(groups)
        .build();
    // Parry builds flat hulls too; as a body they'd have no mass.
    let needs_volume = !desc.shape.needs_unmoved_body();
    if needs_volume && collider.volume() <= MIN_VOLUME {
        return Err(no_volume());
    }
    Ok(collider)
}

/// `None` when a hull or mesh can't be built from the points.
pub(crate) fn shared_shape(shape: &ColliderShape) -> Option<SharedShape> {
    let vectors = |points: &[Vec3]| points.iter().map(|&p| vector(p)).collect::<Vec<_>>();
    match shape {
        ColliderShape::Box { half_extents: h } => Some(SharedShape::cuboid(h[0], h[1], h[2])),
        ColliderShape::Sphere { radius } => Some(SharedShape::ball(*radius)),
        ColliderShape::Capsule {
            half_height,
            radius,
        } => Some(SharedShape::capsule_y(*half_height, *radius)),
        ColliderShape::ConvexHull { points } => SharedShape::convex_hull(&vectors(points)),
        ColliderShape::TriMesh { points, triangles } => {
            SharedShape::trimesh(vectors(points), triangles.clone()).ok()
        }
        ColliderShape::ConvexDecomposition { points, triangles } => Some(
            SharedShape::convex_decomposition(&vectors(points), triangles),
        ),
    }
}

/// Density on every collider, or the body's mass shared by volume.
fn set_masses(colliders: &mut [Collider], mass: MassSpec) {
    match mass {
        MassSpec::Density(density) => colliders.iter_mut().for_each(|c| c.set_density(density)),
        MassSpec::Mass(total) => {
            let volume: f32 = colliders.iter().map(Collider::volume).sum();
            let count = colliders.len() as f32;
            for c in colliders.iter_mut() {
                // A body of flat shapes only (no volume) shares evenly.
                let share = if volume > 0.0 {
                    c.volume() / volume
                } else {
                    1.0 / count
                };
                c.set_mass(total * share);
            }
        }
    }
}

/// Linear between two poses for the position, shortest arc for the rotation.
fn interpolate(from: Pose, to: Pose, t: f32) -> Pose {
    let a = rapier_pose(from);
    let b = rapier_pose(to);
    our_pose(&RPose::from_parts(
        a.translation.lerp(b.translation, t),
        a.rotation.slerp(b.rotation, t),
    ))
}

fn vector(v: Vec3) -> Vector {
    Vector::new(v[0], v[1], v[2])
}

fn array(v: Vector) -> Vec3 {
    [v.x, v.y, v.z]
}

pub(crate) fn rapier_pose(pose: Pose) -> RPose {
    let [x, y, z, w] = pose.rotation;
    RPose::from_parts(
        vector(pose.position),
        Rotation::from_xyzw(x, y, z, w).normalize(),
    )
}

fn our_pose(pose: &RPose) -> Pose {
    let q = pose.rotation;
    Pose {
        position: array(pose.translation),
        rotation: [q.x, q.y, q.z, q.w],
    }
}
