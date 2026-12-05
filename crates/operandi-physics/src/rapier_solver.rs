//! The stage 0-1 rigid-body solver, on Rapier (Apache-2.0).
//!
//! Stage 0 shapes: box, sphere, capsule. Bodies: dynamic, kinematic (held
//! at its start pose, or following a [`KinematicTrack`] with the substeps
//! filled in), static. Rapier runs with `enhanced-determinism` and no
//! threads, bodies go in in `BodyId` order, and a snapshot is Rapier's whole
//! serialised world, so a restored run carries on exactly.

use rapier3d::math::{Pose as RPose, Rotation, Vector};
use rapier3d::prelude::{
    ColliderBuilder, Group, InteractionGroups, InteractionTestMode, PairContacts, PhysicsWorld,
    RigidBodyBuilder, RigidBodyHandle,
};

use crate::error::{PhysicsError, Result};
use crate::results::{BodyState, Contact, FrameState};
use crate::setup::{
    BodyDesc, BodyId, BodyKind, ColliderDesc, ColliderShape, KinematicTrack, MassSpec, Pose,
    SimSetup, Vec3, Velocity,
};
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
    substeps: u32,
}

impl RapierSolver {
    pub fn new(setup: &SimSetup) -> Result<RapierSolver> {
        setup.validate()?;
        let setup = setup.clone().normalized();
        let s = &setup.settings;
        let mut world = PhysicsWorld::new();
        world.gravity = vector(s.gravity);
        world.integration_parameters.dt =
            (s.frame_rate.frame_seconds() / f64::from(s.substeps)) as f32;
        world.integration_parameters.num_solver_iterations = s.iterations as usize;

        let mut bodies = Vec::with_capacity(setup.bodies.len());
        for desc in &setup.bodies {
            let handle = world.insert_body(body_builder(desc));
            let colliders: Vec<&ColliderDesc> = setup
                .colliders
                .iter()
                .filter(|c| c.body == desc.id)
                .collect();
            let total_volume: f32 = colliders.iter().map(|c| c.shape.volume()).sum();
            for collider in colliders {
                world.insert_collider(
                    collider_builder(collider, desc.mass, total_volume),
                    Some(handle),
                );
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
        Ok(RapierSolver {
            world,
            bodies,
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
        FrameState { frame, bodies }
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
            self.world.step();
        }
        Ok(self.current(frame))
    }

    fn current(&self, frame: i32) -> SolvedFrame {
        SolvedFrame {
            state: self.frame_state(frame),
            contacts: self.contacts(),
        }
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
        if !same_bodies || world.bodies.len() != self.bodies.len() {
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

fn collider_builder(desc: &ColliderDesc, mass: MassSpec, body_volume: f32) -> ColliderBuilder {
    let builder = match desc.shape {
        ColliderShape::Box { half_extents: h } => ColliderBuilder::cuboid(h[0], h[1], h[2]),
        ColliderShape::Sphere { radius } => ColliderBuilder::ball(radius),
        ColliderShape::Capsule {
            half_height,
            radius,
        } => ColliderBuilder::capsule_y(half_height, radius),
    };
    let builder = match mass {
        MassSpec::Density(density) => builder.density(density),
        // Shared by volume so the body's total is the given mass.
        MassSpec::Mass(total) => builder.mass(total * desc.shape.volume() / body_volume),
    };
    let groups = InteractionGroups::new(
        Group::from_bits_retain(desc.group.member),
        Group::from_bits_retain(desc.group.filter),
        InteractionTestMode::And,
    );
    builder
        .position(rapier_pose(desc.offset))
        .friction(desc.friction)
        .restitution(desc.restitution)
        .contact_skin(desc.margin)
        .collision_groups(groups)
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

fn rapier_pose(pose: Pose) -> RPose {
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
