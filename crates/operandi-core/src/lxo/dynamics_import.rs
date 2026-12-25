//! LXO import: Modo's dynamics setup as Operandi physics.
//!
//! A Modo scene keeps its dynamics in channels on the bodies (`re…`,
//! the dynamics package) and in its own items: the solver (`solver`),
//! constraints (`consHinge`, `consPoint`, `consSpring`) and forces
//! (`force.wind` …). Bodies link to the solver and their constraints
//! through the `dynamic` graph; on a constraint, ordinal 0 is Modo's Body
//! A and 1 its Body B (the one that moves from the constraint's place).
//!
//! What maps (every mapping is provisional until the Dynamics behaviour
//! spec, PHYS-Q01; the numbers were measured in Modo through its
//! scripting bridge):
//! - rigid bodies: Static → Collider, Kinematic → Kinematic, else
//!   Dynamic; shapes Box, Sphere, Hull, Multi Hull and Convex
//!   Decomposition, Mesh (a moving one becomes a convex hull), Plane (a
//!   1 km box under it, plane_ground); local mass (kg) or density
//!   (kg/m³; world density from the solver); friction, bounce; Never
//!   Deactivates; a wake rule other than Start as Start Asleep; an
//!   impulse on wake as a start velocity and spin; linear and angular
//!   damping (damping); Affected by Gravity off as a gravity scale of 0.
//! - soft bodies as Soft Bodies (soft_body_import.rs).
//! - the solver: gravity, iterations, time scale, and substeps from its
//!   physics rate over the frame rate.
//! - Hinge, Point (as Ball) and Spring (N/m) constraints: bodies, place,
//!   limits, motor, spring stiffness, damping and rest length, breaking
//!   and collisions between the two. A positive Modo hinge angle turns
//!   Body B about the hinge's -Z, ours about X, so ours is turned a
//!   quarter about Y.
//! - Linear (as Directional), Wind, Radial, Drag, Vortex and Turbulence
//!   forces, along or around their Y axis, under their parents: strength
//!   (Invert turns it round, step_scale), wind speed, vortex inward
//!   pull, turbulence octaves and seed, on or off.
//!
//! Everything else is listed in the import report. When the file also
//! holds Modo's cached result (sim_cache_import.rs), that plays back as
//! keys and the solver comes in switched off, so the two don't fight;
//! switching it on simulates in Operandi.
use super::Report;
use super::phase1::{RawItem, number, scene_kind, text};
use crate::Scene;
use crate::physics_constraints::ConstraintType;
use crate::physics_forces::ForceType;
use crate::physics_items::{
    self as pi, BodyRole, ColliderChoice, MassMode, PhysicsBody, PhysicsData,
};
use glam::{DMat4, DQuat, DVec3};
use std::collections::BTreeMap;

/// Modo's graph from bodies to their solver and constraints.
const GRAPH: &str = "dynamic";

fn oid(id: u32) -> u64 {
    u64::from(id) + 1
}

fn on(item: &RawItem, key: &str) -> bool {
    number(item, key).is_some_and(|v| v != 0.0)
}

fn vector(item: &RawItem, base: &str) -> DVec3 {
    let axis = |a: &str| number(item, &format!("{base}.{a}")).unwrap_or(0.0);
    DVec3::new(axis("X"), axis("Y"), axis("Z"))
}

/// What the import left out or brought in only roughly, counted for the
/// report.
#[derive(Default)]
struct Left {
    out: BTreeMap<String, usize>,
    rough: BTreeMap<String, usize>,
}

impl Left {
    fn add(&mut self, what: &str) {
        *self.out.entry(what.to_owned()).or_default() += 1;
    }
    fn approx(&mut self, what: &str) {
        *self.rough.entry(what.to_owned()).or_default() += 1;
    }
}

/// Translates the dynamics of `items` into `scene`. `cached` says the
/// file's cached result was imported as keys.
pub(super) fn apply(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    cached: bool,
    report: &mut Report,
) {
    let mut left = Left::default();
    let solver = items.values().find(|i| i.kind == "solver");
    let mut grounds = BTreeMap::new();
    let bodies = bodies(scene, items, solver, &mut grounds, &mut left);
    if bodies == 0 {
        return;
    }
    if add_solver(scene, solver, cached).is_err() {
        report.omit("Modo dynamics (no room for a Dynamics Solver)");
        return;
    }
    let constraints = constraints(scene, items, &grounds, &mut left);
    let forces = forces(scene, items, step_scale(scene, solver), &mut left);
    let state = if cached {
        ", the solver switched off because Modo's cached result plays back as keys"
    } else {
        ""
    };
    report.notes.push(format!(
        "Modo dynamics: {bodies} bodies, {constraints} constraints and {forces} forces imported{state}"
    ));
    for (what, n) in left.rough {
        report
            .notes
            .push(format!("Modo dynamics, approximated: {n} {what}"));
    }
    for (what, n) in left.out {
        report
            .omissions
            .insert(format!("Modo dynamics: {what} not imported"), n);
    }
}

/// The Dynamics Solver from Modo's, or a default one.
fn add_solver(scene: &mut Scene, modo: Option<&RawItem>, cached: bool) -> crate::Result<u64> {
    let fps = scene.time.rate.as_f64();
    let id = scene.add_dynamics_solver()?;
    let item = scene.item_mut(id).expect("just added");
    if let Some(m) = modo.filter(|m| !m.label().is_empty()) {
        item.name = m.label();
    }
    let Some(s) = item.dynamics_solver_mut() else {
        return Ok(id);
    };
    s.enabled = !cached && modo.is_none_or(|m| number(m, "enable") != Some(0.0));
    let Some(m) = modo else {
        return Ok(id);
    };
    let gravity = vector(m, "gravity");
    if gravity.abs().max_element() <= pi::GRAVITY_LIMIT && m.channels.contains_key("gravity.Y") {
        s.gravity = gravity;
    }
    if let Some(n) = number(m, "numIterations") {
        s.iterations = (n.round().max(0.0) as u32)
            .clamp(*pi::ITERATIONS_RANGE.start(), *pi::ITERATIONS_RANGE.end());
    }
    if let Some(rate) = number(m, "physicsRate").filter(|r| *r > 0.0)
        && fps > 0.0
    {
        let steps = (rate / fps).round().max(1.0) as u32;
        s.substeps = steps.clamp(*pi::SUBSTEPS_RANGE.start(), *pi::SUBSTEPS_RANGE.end());
    }
    if let Some(t) = number(m, "timeScale").filter(|t| pi::TIME_SCALE_RANGE.contains(t)) {
        s.time_scale = t;
    }
    Ok(id)
}

/// Gives every Modo rigid body its physics block; the number made.
/// `grounds` gets each plane mesh's ground (plane_ground).
fn bodies(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    solver: Option<&RawItem>,
    grounds: &mut BTreeMap<u64, u64>,
    left: &mut Left,
) -> usize {
    let world_density = solver.and_then(|s| number(s, "globalDensity"));
    let mut made = 0;
    for raw in items.values() {
        if !scene_kind(&raw.kind) || !on(raw, "reEnable") {
            continue;
        }
        match text(raw, "reType") {
            Some("rigid") => {}
            Some("softbody") => {
                let mut rough = Vec::new();
                let mut out = Vec::new();
                let made_soft = super::soft_body_import::apply(
                    scene,
                    raw,
                    oid(raw.id),
                    |w| rough.push(w.to_owned()),
                    |w| out.push(w.to_owned()),
                );
                rough.iter().for_each(|w| left.approx(w));
                out.iter().for_each(|w| left.add(w));
                if made_soft {
                    made += 1;
                } else {
                    left.add("soft bodies on items without polygons");
                }
                continue;
            }
            Some("curves") => {
                left.add("dynamic curves");
                continue;
            }
            _ => {
                left.add("bodies of an unknown type");
                continue;
            }
        }
        let id = oid(raw.id);
        if !scene.item(id).is_some_and(|i| i.can_be_body()) {
            left.add("bodies on items that can't be bodies");
            continue;
        }
        let body = body(raw, world_density, left);
        if text(raw, "reCollisionShape") == Some("plane") {
            let Ok(ground) = plane_ground(scene, id, body) else {
                left.add("plane shapes (no room for their ground)");
                continue;
            };
            grounds.insert(id, ground);
        } else {
            let item = scene.item_mut(id).expect("checked above");
            item.common.physics = Some(Box::new(PhysicsData::Body(body)));
        }
        made += 1;
    }
    made
}

fn shape(raw: &RawItem, role: BodyRole, left: &mut Left) -> ColliderChoice {
    match text(raw, "reCollisionShape") {
        Some("bbox") => ColliderChoice::Box,
        Some("sphere") => ColliderChoice::Sphere,
        Some("hull") => ColliderChoice::ConvexHull,
        Some("multiHull" | "convexDecomposition") => ColliderChoice::Decomposition,
        Some("mesh") if role != BodyRole::Dynamic => ColliderChoice::Mesh,
        Some("mesh") => {
            left.approx("mesh shapes on moving bodies, made convex hulls");
            ColliderChoice::ConvexHull
        }
        Some("plane") => {
            left.approx("plane shapes, made a 1 km ground box (plane_ground)");
            ColliderChoice::Box
        }
        _ => ColliderChoice::Auto,
    }
}

/// Half the side of the box standing in for Modo's plane, metres.
const PLANE_HALF: f64 = 500.0;

/// Modo's Plane shape is endless and runs through the item's centre, at
/// right angles to its Y axis (measured: a ball dropped beside a small
/// plane mesh lands on the plane's height, and a tilted one rolls it
/// downhill). Operandi has no endless shape, so a 1 km box hangs under
/// the plane, its top face on it, as a locator under the mesh; the mesh
/// itself gets no body.
fn plane_ground(scene: &mut Scene, mesh: u64, mut body: PhysicsBody) -> crate::Result<u64> {
    let (_, turn, at) = scene.world_matrix(mesh)?.to_scale_rotation_translation();
    let name = scene
        .item(mesh)
        .map_or_else(String::new, |i| i.name.clone());
    let id = scene.add_locator_kind(
        crate::render::locator::LocatorKind::Plain,
        &format!("{name} Plane"),
    )?;
    body.shape = ColliderChoice::Box;
    body.size = 2.0 * PLANE_HALF;
    let item = scene.item_mut(id).expect("just added");
    item.transform.translation = at - turn * DVec3::Y * PLANE_HALF;
    item.transform.rotation = item.transform.rotation_order().angles(turn.normalize());
    item.common.physics = Some(Box::new(PhysicsData::Body(body)));
    scene.set_parent(id, Some(mesh), true)?;
    Ok(id)
}

/// One body's block from its Modo channels.
fn body(raw: &RawItem, world_density: Option<f64>, left: &mut Left) -> PhysicsBody {
    let role = if on(raw, "reStatic") {
        BodyRole::Collider
    } else if text(raw, "reState") == Some("kinematic") {
        BodyRole::Kinematic
    } else {
        BodyRole::Dynamic
    };
    let mut b = PhysicsBody {
        role,
        shape: shape(raw, role, left),
        ..PhysicsBody::default()
    };
    let density = match text(raw, "reMassSource") {
        Some("localMass") => {
            if let Some(m) = number(raw, "reMass").filter(|m| pi::MASS_RANGE.contains(m)) {
                b.mass_mode = MassMode::Mass;
                b.mass = m;
            }
            None
        }
        Some("worldDensity") => world_density,
        _ => number(raw, "reDensity"),
    };
    if let Some(d) = density {
        b.density = d.clamp(*pi::DENSITY_RANGE.start(), *pi::DENSITY_RANGE.end());
    }
    if let Some(f) = number(raw, "reFriction") {
        b.friction = f.clamp(*pi::FRICTION_RANGE.start(), *pi::FRICTION_RANGE.end());
    }
    if let Some(r) = number(raw, "reBounce") {
        b.restitution = r.clamp(*pi::RESTITUTION_RANGE.start(), *pi::RESTITUTION_RANGE.end());
    }
    b.may_sleep = !on(raw, "reNeverDeactivates");
    if role != BodyRole::Collider {
        damping(raw, &mut b);
    }
    if number(raw, "reUseGravity") == Some(0.0) {
        b.gravity_scale = 0.0;
    }
    if role == BodyRole::Dynamic {
        motion(raw, &mut b, left);
    }
    extras_left(raw, left);
    b
}

/// A dynamic body's wake rule and start push. Modo's impulse acts as a
/// change of speed: a body with an impulse of 3 leaves at 3 m/s whatever
/// its mass (seen in a simulated scene), so it becomes the start velocity;
/// the torque impulse is taken the same way as a start spin.
fn motion(raw: &RawItem, b: &mut PhysicsBody, left: &mut Left) {
    if text(raw, "reWakeOn").is_some_and(|w| w != "start") {
        b.start_asleep = true;
        left.approx("wake rules, made Start Asleep");
    }
    let limit = DVec3::splat(pi::SPEED_LIMIT);
    let push = vector(raw, "reImpulse");
    let spin = vector(raw, "reTorqueImpulse");
    match text(raw, "reImpulseOn").unwrap_or("off") {
        "off" => {}
        "onWake" => {
            b.velocity = push.clamp(-limit, limit);
            b.spin = spin.clamp(-limit, limit);
        }
        _ if push != DVec3::ZERO || spin != DVec3::ZERO => {
            left.add("continuous impulses");
        }
        _ => {}
    }
}

/// Modo's damping is taken as Bullet's: a share (0 to 1) of the speed
/// lost per second, v × (1 - d)^t. Ours divides by 1 + step × c each
/// step, about v × e^(-c t), so c = -ln(1 - d). With Modo's usual 0.04
/// and 0.1, two springs of a Modo-simulated scene swing as in Modo's
/// cache to 3 decimals over 90 frames.
fn damping(raw: &RawItem, b: &mut PhysicsBody) {
    let rate = |key: &str| {
        let d = number(raw, key).unwrap_or(0.0);
        if d.is_nan() || d <= 0.0 {
            return 0.0;
        }
        (-(1.0 - d.min(1.0 - 1e-9)).ln())
            .clamp(*pi::DAMPING_RANGE.start(), *pi::DAMPING_RANGE.end())
    };
    b.linear_damping = rate("reLinearDamping");
    b.angular_damping = rate("reAngularDamping");
}

/// Body settings Operandi has no equivalent for, when they differ from
/// doing nothing.
fn extras_left(raw: &RawItem, left: &mut Left) {
    if number(raw, "reGlueStrength").unwrap_or(-1.0) > 0.0 {
        left.add("glue strengths");
    }
    if number(raw, "reStickiness").unwrap_or(0.0) > 0.0 {
        left.add("stickiness");
    }
}

/// An item's world matrix: its transform items under its parent's world
/// matrix (the imported parent's, or worked out from the file).
fn world(scene: &Scene, items: &BTreeMap<u32, RawItem>, id: u32) -> DMat4 {
    let stacks = super::phase1::transform_stacks(items);
    let mut ignore = Report::default();
    let mut out = DMat4::IDENTITY;
    let mut at = Some(id);
    // Walks up at most as many parents as there are items (no loops).
    for _ in 0..=items.len() {
        let Some(here) = at else { break };
        if here != id
            && scene.item(oid(here)).is_some()
            && let Ok(m) = scene.world_matrix(oid(here))
        {
            return m * out;
        }
        let stack = stacks.get(&here).map_or(&[][..], |s| s);
        let (t, _) = super::phase1::item_transform(stack, &mut ignore);
        out = t.matrix() * out;
        at = items.get(&here).and_then(|r| r.link("parent"));
    }
    out
}

/// An item's world place and turn.
fn place(scene: &Scene, items: &BTreeMap<u32, RawItem>, id: u32) -> (DVec3, DQuat) {
    let (_, turn, at) = world(scene, items, id).to_scale_rotation_translation();
    (at, turn)
}

/// The bodies a Modo constraint joins: (Body A, Body B), by ordinal.
fn joined(items: &BTreeMap<u32, RawItem>, constraint: u32) -> (Option<u32>, Option<u32>) {
    let mut a = None;
    let mut b = None;
    for raw in items.values() {
        for (graph, target, ordinal) in &raw.links {
            if graph == GRAPH && *target == constraint {
                match ordinal {
                    0 => a = Some(raw.id),
                    _ => b = Some(raw.id),
                }
            }
        }
    }
    (a, b)
}

fn constraint_type(kind: &str) -> Option<ConstraintType> {
    Some(match kind {
        "consHinge" => ConstraintType::Hinge,
        "consPoint" => ConstraintType::Ball,
        "consSpring" => ConstraintType::Spring,
        _ => return None,
    })
}

/// Adds the constraints; the number made. A plane mesh's constraints
/// hold its ground (`grounds`).
fn constraints(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    grounds: &BTreeMap<u64, u64>,
    left: &mut Left,
) -> usize {
    let mut made = 0;
    for raw in items.values().filter(|i| i.kind.starts_with("cons")) {
        let Some(kind) = constraint_type(&raw.kind) else {
            left.add(&format!("{} constraints", raw.kind));
            continue;
        };
        let dynamic = |id: &u32| {
            scene
                .item(oid(*id))
                .and_then(|i| i.physics_body())
                .is_some_and(|b| b.role == BodyRole::Dynamic)
        };
        let (modo_a, modo_b) = joined(items, raw.id);
        // Ours: A moves against B. Modo's B is the one that moves.
        let (ours_a, ours_b) = match (modo_a, modo_b) {
            (a, Some(b)) if dynamic(&b) => (b, a),
            (Some(a), b) => (a, b),
            (None, Some(b)) => (b, None),
            (None, None) => {
                left.add("constraints without bodies");
                continue;
            }
        };
        let ground = |id: u64| grounds.get(&id).copied().unwrap_or(id);
        let ours_b = ours_b
            .map(|b| ground(oid(b)))
            .filter(|id| scene.item(*id).is_some());
        let ours_a = ground(oid(ours_a));
        if scene.item(ours_a).is_none() {
            left.add("constraints on items that weren't imported");
            continue;
        }
        let (mut at, turn) = place(scene, items, raw.id);
        if kind == ConstraintType::Spring
            && let Ok(m) = scene.world_matrix(ours_a)
        {
            // Ours runs from its own place (on A) to the end on B.
            at = m.w_axis.truncate();
        }
        let label = if raw.label().is_empty() {
            kind_label(kind)
        } else {
            raw.label()
        };
        let Ok(id) = scene.add_physics_constraint(kind, ours_a, ours_b, at, &label) else {
            continue;
        };
        settings(scene, id, raw, kind, turn, ours_b);
        made += 1;
    }
    made
}

fn kind_label(kind: ConstraintType) -> String {
    match kind {
        ConstraintType::Hinge => "Hinge",
        ConstraintType::Ball => "Point",
        _ => "Spring",
    }
    .to_owned()
}

/// A new constraint's turn and settings from Modo's.
fn settings(
    scene: &mut Scene,
    id: u64,
    raw: &RawItem,
    kind: ConstraintType,
    turn: DQuat,
    b: Option<u64>,
) {
    let spring_end = b
        .and_then(|b| scene.world_matrix(b).ok())
        .map(|m| m.w_axis.truncate());
    let item = scene.item_mut(id).expect("just added");
    let turn = if kind == ConstraintType::Hinge {
        turn * DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2)
    } else {
        turn
    };
    item.transform.rotation = item.transform.rotation_order().angles(turn.normalize());
    let Some(PhysicsData::Constraint(c)) = item.common.physics.as_deref_mut() else {
        return;
    };
    c.enabled = number(raw, "enable") != Some(0.0);
    c.collide = on(raw, "subCollisions");
    if on(raw, "breakable") {
        c.break_force = number(raw, "stressBreak").filter(|f| *f > 0.0);
    }
    match kind {
        ConstraintType::Hinge => {
            c.limited = on(raw, "rotateLimit");
            c.lower = number(raw, "lowerRotateLimit").unwrap_or(c.lower);
            c.upper = number(raw, "upperRotateLimit").unwrap_or(c.upper);
            c.motor = on(raw, "motorEnable");
            c.motor_speed = number(raw, "motorTargetVelocity").unwrap_or(c.motor_speed);
            c.motor_force = number(raw, "motorMaxForce").unwrap_or(c.motor_force);
        }
        ConstraintType::Spring => {
            if let Some(end) = spring_end {
                c.spring_end = end;
            }
            c.stiffness = number(raw, "stiffness").unwrap_or(c.stiffness);
            c.damping = number(raw, "damping").unwrap_or(c.damping);
            c.rest_length = number(raw, "restLength").filter(|l| *l >= 0.0);
        }
        _ => {}
    }
}

fn force_type(kind: &str) -> Option<ForceType> {
    Some(match kind {
        "force.linear" => ForceType::Directional,
        "force.wind" => ForceType::Wind,
        "force.radial" => ForceType::Radial,
        "force.drag" => ForceType::Drag,
        "force.vortex" => ForceType::Vortex,
        "force.turbulence" => ForceType::Turbulence,
        _ => return None,
    })
}

/// Modo applies a force's strength once per frame spread over the
/// solver's steps, so it acts as strength × frame rate / physics rate
/// newtons (measured in Modo: a Linear force of 1 at 30 fps moves a 1 kg
/// body as 0.5 N at a physics rate of 60, 0.25 N at 120, 0.125 N at 240).
fn step_scale(scene: &Scene, solver: Option<&RawItem>) -> f64 {
    let fps = scene.time.rate.as_f64();
    match solver.and_then(|s| number(s, "physicsRate")) {
        Some(rate) if rate > 0.0 && fps > 0.0 => fps / rate,
        _ => 1.0,
    }
}

/// How Modo's wind compares with ours: one measured case (strength 1,
/// speed 0.5, physics rate 120 at 30 fps) moved a 1 kg body as our wind
/// does at 0.07 of the stepped strength.
const WIND_SCALE: f64 = 0.07;
/// Modo's vortex grows with the distance from its axis (about 0.3 N per
/// metre for a strength of 1, stepped); ours is the same everywhere, so
/// it is taken at 1 m.
const VORTEX_SCALE: f64 = 0.3;

/// A force's Operandi strength and whether it is per kilogram, from
/// Modo's strength (Invert applied) and the step scale.
fn strength(kind: ForceType, s: f64, scale: f64, left: &mut Left) -> (f64, bool) {
    let s = s * scale;
    match kind {
        // Modo's Radial pulls in for a positive strength, ours pushes out.
        ForceType::Radial => (-s, false),
        // Slows a body by about strength per second whatever its mass.
        ForceType::Drag => (s, true),
        ForceType::Wind => {
            left.approx("wind forces (measured once; Modo's depends on mass, ours doesn't)");
            (s * WIND_SCALE, false)
        }
        ForceType::Vortex => {
            left.approx("vortex forces (Modo's grows with the distance, ours is taken at 1 m)");
            (s * VORTEX_SCALE, false)
        }
        _ => (s, false),
    }
}

/// Adds the forces; the number made.
fn forces(scene: &mut Scene, items: &BTreeMap<u32, RawItem>, scale: f64, left: &mut Left) -> usize {
    let mut made = 0;
    for raw in items.values().filter(|i| i.kind.starts_with("force.")) {
        let Some(kind) = force_type(&raw.kind) else {
            // Modo's Newton force doesn't move rigid bodies (measured).
            left.add(&format!("{} forces", raw.kind));
            continue;
        };
        let (at, turn) = place(scene, items, raw.id);
        let mut transform = crate::scene::Transform {
            translation: at,
            ..Default::default()
        };
        transform.rotation = transform.rotation_order().angles(turn.normalize());
        let label = if raw.label().is_empty() {
            kind.label().to_owned()
        } else {
            raw.label()
        };
        let Ok(id) = scene.add_physics_force(kind, transform, &label) else {
            continue;
        };
        let given = number(raw, "strength").map(|s| if on(raw, "invert") { -s } else { s });
        let modo_strength = given.map(|s| strength(kind, s, scale, left));
        let item = scene.item_mut(id).expect("just added");
        let Some(PhysicsData::Force(f)) = item.common.physics.as_deref_mut() else {
            continue;
        };
        f.enabled = number(raw, "enable") != Some(0.0);
        if let Some((s, per_mass)) = modo_strength {
            f.strength = s;
            f.per_mass = per_mass;
        }
        match kind {
            ForceType::Wind => f.speed = number(raw, "speed").unwrap_or(f.speed),
            ForceType::Vortex => f.inward = number(raw, "inward").unwrap_or(f.inward),
            ForceType::Turbulence => {
                f.octaves =
                    number(raw, "octaves").map_or(f.octaves, |o| o.round().clamp(1.0, 8.0) as _);
                f.seed = number(raw, "seed").map_or(f.seed, |s| s.max(0.0) as u32);
            }
            _ => {}
        }
        made += 1;
    }
    made
}
