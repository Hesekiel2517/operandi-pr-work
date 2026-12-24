//! Constraints on the AVBD solver (stage 2): each joint is a handful of
//! rows, scalar constraints `C = 0` (held axes) or `C ≥ 0` (limits), each
//! with its own force and stiffness that ramp up like a contact's until
//! the row holds. A motor is a row whose force is capped; a spring is a
//! plain stiff spring with no row of its own.
//!
//! The joint model (the error at the step's start eased out by `ALPHA`,
//! the stiffness ramp, the geometric stiffness of a ball joint, breaking
//! on force) is ported from avbd-demo3d (`joint.cpp`, `spring.cpp`) by
//! Chris Giles, MIT licence; its notice is in LICENSES/MIT-avbd-demo3d.txt.
//! Added here: joint frames that start turned, hinge and slider rows,
//! limits, motors, spring damping, joints to the world, break torque, and
//! angular rows measured at a lever (the bodies' reach) so they use the
//! same stiffness numbers as the linear ones.

use parry3d::math::{Matrix, Rotation, Vector};
use serde::{Deserialize, Serialize};

use crate::avbd_contacts::{BodyView, stiffness_scale, tuning};
use crate::avbd_math::{System6, outer, rotation_between};
use crate::constraint::{ConstraintDesc, ConstraintId, ConstraintKind, Motor};
use crate::setup::Vec3;

/// Rows of one joint: three linear, three angular, lower and upper limit,
/// motor. A joint uses the ones its kind needs.
const ROWS: usize = 9;
const LIN: usize = 0;
const ANG: usize = 3;
const LOWER: usize = 6;
const UPPER: usize = 7;
const MOTOR: usize = 8;
/// A joint's angular rows act at least this far out, metres.
const MIN_LEVER: f32 = 0.01;

/// What a step changes: goes into the snapshot.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct JointState {
    pub penalty: [f32; ROWS],
    /// Force of each row, newtons (angular rows: at the lever).
    pub lambda: [f32; ROWS],
    /// Each row's error at the start of the substep; for the motor, where
    /// the joint was; for a spring, its stretch.
    pub c0: [f32; ROWS],
    pub broken: bool,
}

/// What kind of rows a joint has.
#[derive(Clone, Copy, Debug)]
enum Rows {
    Fixed,
    Ball,
    Hinge {
        limits: Option<[f32; 2]>,
        motor: Option<Motor>,
    },
    Slider {
        limits: Option<[f32; 2]>,
        motor: Option<Motor>,
    },
    Spring {
        rest: f32,
        stiffness: f32,
        damping: f32,
    },
}

/// One constraint as the AVBD solver keeps it.
pub(crate) struct Joint {
    pub id: ConstraintId,
    /// Body indices; `None` is the world.
    pub bodies: [Option<u32>; 2],
    /// The anchor on each body, in its frame around its centre of mass.
    r: [Vector; 2],
    /// The joint frame's turn in each body's frame.
    f: [Rotation; 2],
    rows: Rows,
    /// Angular rows act this far out, metres.
    lever: f32,
    /// Multiplies the tuning's stiffness numbers.
    scale: f32,
    break_force: f32,
    break_torque: f32,
    /// Whether the two bodies may not collide.
    pub keeps_apart: bool,
}

/// A body as a joint sees it at its start: centre of mass, turn, reach
/// and mass (zero when the solver doesn't move it).
pub(crate) struct JointBody {
    pub x: Vector,
    pub q: Rotation,
    pub radius: f32,
    pub mass: f32,
}

/// The world, for a joint with one body.
const WORLD: BodyView = BodyView {
    x: Vector::ZERO,
    q: Rotation::IDENTITY,
    dx: Vector::ZERO,
    dq: Vector::ZERO,
    q0: Rotation::IDENTITY,
    mass: 0.0,
};

fn rotation(q: crate::setup::Quat) -> Rotation {
    Rotation::from_xyzw(q[0], q[1], q[2], q[3]).normalize()
}

fn point(p: Vec3) -> Vector {
    Vector::from_array(p)
}

impl Joint {
    /// The joint for `c`; `body` finds a body's index and start.
    pub fn new(
        c: &ConstraintDesc,
        body: impl Fn(crate::setup::BodyId) -> Option<(u32, JointBody)>,
        h: f32,
    ) -> Joint {
        // Rows measure the second side against the first (`Geometry`), and
        // the joint measures A against B: B (or the world) goes first.
        let a = c.body_b.and_then(&body);
        let b = body(c.body_a);
        let frame_q = rotation(c.frame.rotation);
        let frame_p = point(c.frame.position);
        let local = |side: &Option<(u32, JointBody)>, p: Vector| match side {
            Some((_, jb)) => (jb.q.conjugate() * (p - jb.x), jb.q.conjugate() * frame_q),
            None => (p, frame_q),
        };
        let anchor_b = match c.kind {
            ConstraintKind::Spring { anchor_b, .. } => point(anchor_b),
            _ => frame_p,
        };
        let (ra, fa) = local(&a, anchor_b);
        let (rb, fb) = local(&b, frame_p);
        let rows = match c.kind {
            ConstraintKind::Fixed | ConstraintKind::Bond => Rows::Fixed,
            ConstraintKind::Ball => Rows::Ball,
            ConstraintKind::Hinge { limits, motor } => Rows::Hinge { limits, motor },
            ConstraintKind::Slider { limits, motor } => Rows::Slider { limits, motor },
            ConstraintKind::Spring {
                rest_length,
                stiffness,
                damping,
                ..
            } => Rows::Spring {
                rest: rest_length,
                stiffness,
                damping,
            },
        };
        let reach = |side: &Option<(u32, JointBody)>| side.as_ref().map_or(0.0, |s| s.1.radius);
        let lighter = [&a, &b]
            .iter()
            .filter_map(|s| s.as_ref().map(|s| s.1.mass))
            .filter(|&m| m > 0.0)
            .fold(f32::INFINITY, f32::min);
        let (break_force, break_torque) = c.break_limits();
        Joint {
            id: c.id,
            bodies: [a.as_ref().map(|s| s.0), b.as_ref().map(|s| s.0)],
            r: [ra, rb],
            f: [fa, fb],
            rows,
            lever: (reach(&a) + reach(&b)).max(MIN_LEVER),
            scale: stiffness_scale(if lighter.is_finite() { lighter } else { 1.0 }, h),
            break_force,
            break_torque,
            keeps_apart: !c.collide_connected && c.body_b.is_some(),
        }
    }

    fn views(&self, bodies: &[BodyView]) -> [BodyView; 2] {
        self.bodies.map(|b| b.map_or(WORLD, |i| bodies[i as usize]))
    }

    /// Every row the joint uses, worked out where the bodies are now.
    fn rows(&self, bodies: &[BodyView], state: &JointState, h: f32) -> [Option<Row>; ROWS] {
        let [a, b] = self.views(bodies);
        let g = Geometry::new(self, &a, &b);
        let mut rows = [None; ROWS];
        let lever = self.lever;
        match self.rows {
            Rows::Fixed => {
                g.linear_world(&mut rows);
                g.angular_world(&mut rows, lever);
            }
            Rows::Ball => g.linear_world(&mut rows),
            Rows::Hinge { limits, motor } => {
                g.linear_world(&mut rows);
                g.hinge_swing(&mut rows, lever);
                let turn = g.hinge_angle(lever);
                free_axis(&mut rows, turn, lever, limits, motor, state, h);
            }
            Rows::Slider { limits, motor } => {
                g.slider_sideways(&mut rows);
                g.angular_world(&mut rows, lever);
                free_axis(&mut rows, g.slide(), 1.0, limits, motor, state, h);
            }
            Rows::Spring { .. } => {}
        }
        rows
    }

    /// At the start of a substep (bodies where they started it): keeps
    /// each row's error and warm-starts its force and stiffness (paper,
    /// eq. 19).
    pub fn start_step(&self, state: &mut JointState, bodies: &[BodyView], h: f32) {
        use tuning::*;
        if state.broken {
            return;
        }
        if let Rows::Spring { .. } = self.rows {
            state.c0[LIN] = self.spring(bodies).map_or(0.0, |s| s.c);
            return;
        }
        let (lo, hi) = (PENALTY_MIN * self.scale, PENALTY_MAX * self.scale);
        // The motor's row measures from where the joint is now.
        let mut fresh = state.clone();
        fresh.c0 = [0.0; ROWS];
        let rows = self.rows(bodies, &fresh, h);
        for (k, row) in rows.iter().enumerate() {
            match row {
                Some(row) => {
                    state.c0[k] = if k == MOTOR { row.at } else { row.c };
                    state.lambda[k] *= ALPHA * GAMMA;
                    state.penalty[k] = (state.penalty[k] * GAMMA).clamp(lo, hi);
                }
                None => {
                    state.lambda[k] = 0.0;
                    state.penalty[k] = 0.0;
                }
            }
        }
    }

    /// Adds the joint's forces on `body` and their stiffness to its system
    /// (paper, eqs. 5 and 6).
    pub fn stamp(
        &self,
        state: &JointState,
        body: u32,
        bodies: &[BodyView],
        h: f32,
        sys: &mut System6,
        rhs: &mut [Vector; 2],
    ) {
        if state.broken {
            return;
        }
        let which = usize::from(self.bodies[0] != Some(body));
        if let Rows::Spring {
            stiffness, damping, ..
        } = self.rows
        {
            if let Some(s) = self.spring(bodies) {
                let k = stiffness + damping / h;
                let f = stiffness * s.c + damping * (s.c - state.c0[LIN]) / h;
                let (lin, ang) = s.jacobian(which);
                add(sys, rhs, lin, ang, k, f);
            }
            return;
        }
        let rows = self.rows(bodies, state, h);
        let mut world_forces = [0.0; 3];
        for (k, row) in rows.iter().enumerate() {
            let Some(row) = row else { continue };
            let f = force(row, state, k);
            if row.one_sided() && f == 0.0 && state.lambda[k] == 0.0 && state.c0[k] > 0.0 {
                continue; // a limit not reached adds nothing
            }
            if k < ANG {
                world_forces[k] = f;
            }
            let (lin, ang) = row.jacobian(which);
            add(sys, rhs, lin, ang, state.penalty[k], f);
        }
        // A ball joint's arm turns with the body: the reference's diagonal
        // stand-in for that part of the Hessian keeps it stable.
        if self.linear_rows_in_world() {
            let [a, b] = self.views(bodies);
            let arm = if which == 0 {
                a.q * self.r[0]
            } else {
                -(b.q * self.r[1])
            };
            sys.ang += geometric_stiffness(Vector::from_array(world_forces), arm);
        }
    }

    fn linear_rows_in_world(&self) -> bool {
        matches!(self.rows, Rows::Fixed | Rows::Ball | Rows::Hinge { .. })
    }

    /// After a sweep: keeps each row's force, ramps up the stiffness of
    /// rows that still don't hold (paper, eq. 16), and breaks the joint
    /// when its force or torque passes the limit.
    pub fn update(&self, state: &mut JointState, bodies: &[BodyView], h: f32) {
        use tuning::*;
        if state.broken || matches!(self.rows, Rows::Spring { .. }) {
            return;
        }
        let (beta, hi) = (BETA * self.scale, PENALTY_MAX * self.scale);
        let rows = self.rows(bodies, state, h);
        for (k, row) in rows.iter().enumerate() {
            let Some(row) = row else { continue };
            let f = force(row, state, k);
            state.lambda[k] = f;
            let capped = f <= row.lo || f >= row.hi;
            let reached = !row.one_sided() || f < 0.0;
            if reached && !(capped && k == MOTOR) {
                let c = stabilised(row, state, k);
                state.penalty[k] = (state.penalty[k] + beta * c.abs()).min(hi);
            }
        }
        let (force, torque) = self.load(state);
        if force > self.break_force || torque > self.break_torque {
            *state = JointState {
                broken: true,
                ..JointState::default()
            };
        }
    }

    /// The force (N) and torque (N·m) the joint holds with now.
    fn load(&self, state: &JointState) -> (f32, f32) {
        let l = &state.lambda;
        let mut lin = l[LIN] * l[LIN] + l[LIN + 1] * l[LIN + 1] + l[LIN + 2] * l[LIN + 2];
        let mut ang = l[ANG] * l[ANG] + l[ANG + 1] * l[ANG + 1] + l[ANG + 2] * l[ANG + 2];
        let free = l[LOWER] * l[LOWER] + l[UPPER] * l[UPPER] + l[MOTOR] * l[MOTOR];
        match self.rows {
            Rows::Hinge { .. } => ang += free,
            Rows::Slider { .. } => lin += free,
            _ => {}
        }
        (lin.sqrt(), ang.sqrt() * self.lever)
    }

    /// The spring's stretch and direction now, if its anchors are apart.
    fn spring(&self, bodies: &[BodyView]) -> Option<SpringNow> {
        let Rows::Spring { rest, .. } = self.rows else {
            return None;
        };
        let [a, b] = self.views(bodies);
        let ra = a.q * self.r[0];
        let rb = b.q * self.r[1];
        let d = (a.x + ra) - (b.x + rb);
        let length = d.length();
        if length <= 1.0e-6 {
            return None;
        }
        Some(SpringNow {
            c: length - rest,
            n: d / length,
            ra,
            rb,
        })
    }
}

struct SpringNow {
    c: f32,
    /// From B's anchor to A's.
    n: Vector,
    ra: Vector,
    rb: Vector,
}

impl SpringNow {
    fn jacobian(&self, which: usize) -> (Vector, Vector) {
        if which == 0 {
            (self.n, self.ra.cross(self.n))
        } else {
            (-self.n, self.rb.cross(-self.n))
        }
    }
}

/// One scalar constraint: its error, how it changes as each body moves
/// (`lin` for A; B's is `-lin`), and the bounds of its force.
#[derive(Clone, Copy, Debug)]
struct Row {
    c: f32,
    lin: Vector,
    ang_a: Vector,
    ang_b: Vector,
    lo: f32,
    hi: f32,
    /// Held axes and limits are corrected over later steps (`ALPHA`); a
    /// motor is not.
    stabilised: bool,
    /// For the motor: where the joint is (angle at the lever, or slide).
    at: f32,
}

impl Row {
    fn held(c: f32, lin: Vector, ang_a: Vector, ang_b: Vector) -> Row {
        Row {
            c,
            lin,
            ang_a,
            ang_b,
            lo: f32::NEG_INFINITY,
            hi: f32::INFINITY,
            stabilised: true,
            at: 0.0,
        }
    }

    fn one_sided(&self) -> bool {
        self.hi == 0.0 && self.lo == f32::NEG_INFINITY
    }

    fn jacobian(&self, which: usize) -> (Vector, Vector) {
        if which == 0 {
            (self.lin, self.ang_a)
        } else {
            (-self.lin, self.ang_b)
        }
    }

    fn negated(self) -> Row {
        Row {
            c: -self.c,
            lin: -self.lin,
            ang_a: -self.ang_a,
            ang_b: -self.ang_b,
            ..self
        }
    }
}

/// The row's error with the start error eased out (held rows always,
/// limits only when they started past it, like contacts).
fn stabilised(row: &Row, state: &JointState, k: usize) -> f32 {
    let c0 = state.c0[k];
    if row.stabilised && (!row.one_sided() || c0 < 0.0) {
        row.c - tuning::ALPHA * c0
    } else {
        row.c
    }
}

fn force(row: &Row, state: &JointState, k: usize) -> f32 {
    let f = state.penalty[k] * stabilised(row, state, k) + state.lambda[k];
    f.clamp(row.lo, row.hi)
}

fn add(sys: &mut System6, rhs: &mut [Vector; 2], lin: Vector, ang: Vector, k: f32, f: f32) {
    sys.lin += outer(lin, lin) * k;
    sys.ang += outer(ang, ang) * k;
    sys.cross += outer(ang, lin) * k;
    rhs[0] += lin * f;
    rhs[1] += ang * f;
}

/// The reference's `diagonalize` of the ball joint's geometric stiffness
/// for forces `f` along the world axes at arm `v`: the column lengths of
/// `Σₖ fₖ (v eₖᵀ − vₖ I)`.
fn geometric_stiffness(f: Vector, v: Vector) -> Matrix {
    let fv = f.dot(v);
    let col = |j: usize| {
        let mut c = v * f[j];
        c[j] -= fv;
        c.length()
    };
    Matrix::from_diagonal(Vector::new(col(0), col(1), col(2)))
}

/// The hinge's or slider's free axis: its limits and motor rows. `turn`
/// is the joint's position along the axis as a row (angle times the
/// lever, or slide), `unit` what one radian or metre is in it.
fn free_axis(
    rows: &mut [Option<Row>; ROWS],
    turn: Row,
    unit: f32,
    limits: Option<[f32; 2]>,
    motor: Option<Motor>,
    state: &JointState,
    h: f32,
) {
    if let Some([lo, hi]) = limits {
        let below = Row {
            c: turn.c - lo * unit,
            hi: 0.0,
            ..turn
        };
        rows[LOWER] = Some(below);
        let above = Row {
            c: turn.c - hi * unit,
            ..turn
        }
        .negated();
        rows[UPPER] = Some(Row { hi: 0.0, ..above });
    }
    if let Some(m) = motor {
        let cap = m.max_force / unit;
        // How far it turned since the substep began, against how far the
        // motor wants it to.
        let moved = wrap(turn.c - state.c0[MOTOR], unit);
        rows[MOTOR] = Some(Row {
            c: moved - m.velocity * h * unit,
            lo: -cap,
            hi: cap,
            stabilised: false,
            at: turn.c,
            ..turn
        });
    }
}

/// A hinge angle difference (at the lever) brought back into a half turn
/// each way; a slide is left alone.
fn wrap(delta: f32, unit: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    if unit == 1.0 {
        return delta;
    }
    let turns = delta / unit;
    let wrapped = turns - TAU * ((turns + PI) / TAU).floor();
    wrapped * unit
}

/// Where both sides of a joint are now.
struct Geometry {
    /// The anchors relative to each centre of mass, world axes.
    ra: Vector,
    rb: Vector,
    /// A's anchor minus B's.
    d: Vector,
    /// The joint frame as each body carries it.
    frame_a: Rotation,
    frame_b: Rotation,
}

impl Geometry {
    fn new(j: &Joint, a: &BodyView, b: &BodyView) -> Geometry {
        let ra = a.q * j.r[0];
        let rb = b.q * j.r[1];
        Geometry {
            ra,
            rb,
            d: (a.x + ra) - (b.x + rb),
            frame_a: a.q * j.f[0],
            frame_b: b.q * j.f[1],
        }
    }

    fn linear(&self, axis: Vector) -> Row {
        Row::held(
            axis.dot(self.d),
            axis,
            self.ra.cross(axis),
            self.rb.cross(-axis),
        )
    }

    /// The anchors held together along the world axes.
    fn linear_world(&self, rows: &mut [Option<Row>; ROWS]) {
        for (k, axis) in [Vector::X, Vector::Y, Vector::Z].into_iter().enumerate() {
            rows[LIN + k] = Some(self.linear(axis));
        }
    }

    /// The anchors held together across the slider's axis.
    fn slider_sideways(&self, rows: &mut [Option<Row>; ROWS]) {
        rows[LIN + 1] = Some(self.linear(self.frame_a * Vector::Y));
        rows[LIN + 2] = Some(self.linear(self.frame_a * Vector::Z));
    }

    /// How far B slid from A along the axis, as a row.
    fn slide(&self) -> Row {
        let x = self.frame_a * Vector::X;
        Row::held(-x.dot(self.d), -x, self.ra.cross(-x), self.rb.cross(x))
    }

    /// Both frames turned alike, about every world axis.
    fn angular_world(&self, rows: &mut [Option<Row>; ROWS], lever: f32) {
        let e = rotation_between(self.frame_a, self.frame_b);
        for (k, axis) in [Vector::X, Vector::Y, Vector::Z].into_iter().enumerate() {
            rows[ANG + k] = Some(Row::held(
                lever * axis.dot(e),
                Vector::ZERO,
                -axis * lever,
                axis * lever,
            ));
        }
    }

    /// The hinge axes kept in line (B's X across A's Y and Z).
    fn hinge_swing(&self, rows: &mut [Option<Row>; ROWS], lever: f32) {
        let swing = (self.frame_a * Vector::X).cross(self.frame_b * Vector::X);
        for k in 1..3 {
            let axis = self.frame_a * [Vector::X, Vector::Y, Vector::Z][k];
            rows[ANG + k] = Some(Row::held(
                lever * axis.dot(swing),
                Vector::ZERO,
                -axis * lever,
                axis * lever,
            ));
        }
    }

    /// B's turn against A about the hinge axis, at the lever, as a row.
    fn hinge_angle(&self, lever: f32) -> Row {
        let mut rel = self.frame_a.conjugate() * self.frame_b;
        if rel.w < 0.0 {
            rel = -rel;
        }
        let angle = 2.0 * rel.x.atan2(rel.w);
        let axis = self.frame_a * Vector::X;
        Row::held(lever * angle, Vector::ZERO, -axis * lever, axis * lever)
    }
}

/// The joints' starting states, one per joint.
pub(crate) fn fresh_states(joints: &[Joint]) -> Vec<JointState> {
    joints.iter().map(|_| JointState::default()).collect()
}

/// Constraints broken so far, in id order (joints are in id order).
pub(crate) fn broken(joints: &[Joint], states: &[JointState]) -> Vec<ConstraintId> {
    joints
        .iter()
        .zip(states)
        .filter(|(_, s)| s.broken)
        .map(|(j, _)| j.id)
        .collect()
}
