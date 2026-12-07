//! Constraints on the Rapier solver (stage 2): each one is a Rapier
//! impulse joint with its frame set on both bodies. A joint to the world
//! hangs on one fixed body without colliders that only joints use.
//!
//! Rapier has no break force of its own: after every substep the joint's
//! impulses (one per held axis) are turned into a force and a torque, and
//! a joint past its limits is taken out of the world for good. The world
//! is the whole snapshot, so which joints are broken restores with it.

use rapier3d::math::Vector;
use rapier3d::prelude::{
    GenericJoint, GenericJointBuilder, ImpulseJointHandle, JointAxesMask, JointAxis, MotorModel,
    PhysicsWorld, RigidBodyBuilder, RigidBodyHandle,
};

use crate::constraint::{ConstraintDesc, ConstraintId, ConstraintKind, Motor};
use crate::rapier_solver::rapier_pose;
use crate::setup::{BodyId, Pose};

/// The world anchor's `user_data`: no body id is this.
pub(crate) const WORLD_ANCHOR: u128 = u128::MAX;

/// A motor holds its speed this hard (N·s/m or N·m·s/rad); its
/// `max_force` is what really limits it.
const MOTOR_DAMPING: f32 = 1.0e6;

/// One constraint as the Rapier solver keeps it.
#[derive(Clone, Debug)]
pub(crate) struct JointSlot {
    pub id: ConstraintId,
    pub handle: ImpulseJointHandle,
    /// Body A (Rapier's second body) and the joint's anchor on it.
    pub body: RigidBodyHandle,
    pub anchor: Vector,
    /// Force (N) and torque (N·m) past which it breaks.
    pub break_force: f32,
    pub break_torque: f32,
}

/// Adds every constraint to `world`; `body` finds a body's handle and
/// start pose. Returns the slots in constraint order and the world
/// anchor, if a constraint needed one.
pub(crate) fn insert_joints(
    world: &mut PhysicsWorld,
    constraints: &[ConstraintDesc],
    body: impl Fn(BodyId) -> Option<(RigidBodyHandle, Pose)>,
) -> (Vec<JointSlot>, Option<RigidBodyHandle>) {
    let mut anchor = None;
    let mut slots = Vec::with_capacity(constraints.len());
    for c in constraints {
        // Validated: body A is in the setup, and so is B when named.
        let Some((handle_a, pose_a)) = body(c.body_a) else {
            continue;
        };
        let (handle_b, pose_b) = match c.body_b.and_then(&body) {
            Some(b) => b,
            None => {
                let handle = *anchor.get_or_insert_with(|| {
                    world.insert_body(RigidBodyBuilder::fixed().user_data(WORLD_ANCHOR))
                });
                (handle, Pose::IDENTITY)
            }
        };
        // Rapier moves its second body against its first: A against B.
        let joint = generic_joint(c, pose_a, pose_b);
        let handle = world.insert_impulse_joint(handle_b, handle_a, joint);
        let (break_force, break_torque) = c.break_limits();
        let anchor = rapier_pose(pose_a).inverse() * rapier_pose(c.frame);
        slots.push(JointSlot {
            id: c.id,
            handle,
            body: handle_a,
            anchor: anchor.translation,
            break_force,
            break_torque,
        });
    }
    (slots, anchor)
}

/// The Rapier joint for `c` between bodies that start at `pose_a` and
/// `pose_b` (the world anchor's is the identity).
fn generic_joint(c: &ConstraintDesc, pose_a: Pose, pose_b: Pose) -> GenericJoint {
    let frame = rapier_pose(c.frame);
    let local_a = rapier_pose(pose_a).inverse() * frame;
    let mut local_b = rapier_pose(pose_b).inverse() * frame;
    // Body B (or the world) is Rapier's first body, A its second.
    let builder = match c.kind {
        ConstraintKind::Fixed | ConstraintKind::Bond => {
            GenericJointBuilder::new(JointAxesMask::LOCKED_FIXED_AXES)
        }
        ConstraintKind::Ball => GenericJointBuilder::new(JointAxesMask::LOCKED_SPHERICAL_AXES),
        ConstraintKind::Hinge { limits, motor } => free_axis(
            GenericJointBuilder::new(JointAxesMask::LOCKED_REVOLUTE_AXES),
            JointAxis::AngX,
            limits,
            motor,
        ),
        ConstraintKind::Slider { limits, motor } => free_axis(
            GenericJointBuilder::new(JointAxesMask::LOCKED_PRISMATIC_AXES),
            JointAxis::LinX,
            limits,
            motor,
        ),
        ConstraintKind::Spring {
            anchor_b,
            rest_length,
            stiffness,
            damping,
        } => {
            let at_b = rapier_pose(Pose::at(anchor_b));
            local_b = rapier_pose(pose_b).inverse() * at_b;
            // Rapier's spring joint: the anchors' distance driven towards
            // the rest length by a force-based position motor.
            GenericJointBuilder::new(JointAxesMask::empty())
                .coupled_axes(JointAxesMask::LIN_AXES)
                .motor_position(JointAxis::LinX, rest_length, stiffness, damping)
                .motor_model(JointAxis::LinX, MotorModel::ForceBased)
        }
    };
    builder
        .local_frame1(local_b)
        .local_frame2(local_a)
        .contacts_enabled(c.collide_connected)
        .build()
}

fn free_axis(
    mut builder: GenericJointBuilder,
    axis: JointAxis,
    limits: Option<[f32; 2]>,
    motor: Option<Motor>,
) -> GenericJointBuilder {
    if let Some(limits) = limits {
        builder = builder.limits(axis, limits);
    }
    if let Some(m) = motor {
        builder = builder
            .motor_model(axis, MotorModel::ForceBased)
            .motor_velocity(axis, m.velocity, MOTOR_DAMPING)
            .motor_max_force(axis, m.max_force);
    }
    builder
}

/// After a substep: takes out every joint whose force or torque went past
/// its limits. Rapier runs its solver iterations as small steps of their
/// own, and a joint's impulses are those of the last one.
pub(crate) fn break_overloaded(world: &mut PhysicsWorld, slots: &[JointSlot]) {
    let p = &world.integration_parameters;
    let dt = p.dt / p.num_solver_iterations.max(1) as f32;
    for slot in slots {
        if slot.break_force.is_infinite() && slot.break_torque.is_infinite() {
            continue;
        }
        let Some(joint) = world.impulse_joints.get(slot.handle) else {
            continue; // broken already
        };
        let i = joint.impulses;
        let (lin, ang) = (
            Vector::new(i[0], i[1], i[2]) / dt,
            Vector::new(i[3], i[4], i[5]) / dt,
        );
        let torque = match world.bodies.get(slot.body) {
            // Rapier pushes body A through its centre of mass: the torque
            // about the joint is that force's moment about the anchor (in
            // the joint's frame on B) plus what the turning rows take.
            Some(a) => {
                let frame = world
                    .bodies
                    .get(joint.body1())
                    .map_or(joint.data.local_frame1.rotation, |b| {
                        b.position().rotation * joint.data.local_frame1.rotation
                    });
                let arm = a.center_of_mass() - a.position().transform_point(slot.anchor);
                (frame * ang + arm.cross(frame * lin)).length()
            }
            None => ang.length(),
        };
        if lin.length() > slot.break_force || torque > slot.break_torque {
            world.remove_impulse_joint(slot.handle);
        }
    }
}

/// The constraints broken so far, in id order.
pub(crate) fn broken(world: &PhysicsWorld, slots: &[JointSlot]) -> Vec<ConstraintId> {
    slots
        .iter()
        .filter(|s| !world.impulse_joints.contains(s.handle))
        .map(|s| s.id)
        .collect()
}
