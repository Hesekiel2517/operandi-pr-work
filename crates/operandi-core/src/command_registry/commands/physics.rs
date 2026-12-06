//! Physics: bodies, Dynamics Solvers, simulating and baking (one section
//! of `COMMANDS`, in table order; physics_commands.rs runs them). The map
//! has no physics commands: the names are Operandi's own placeholders.
use super::*;

const ITEM: JsonArg = jopt("item", "integer", "The item; default the selected items.");
const SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "type, shape, massMode, density, mass, friction, bounce, margin, velocity, spin, sleep, group, filter, size or solver.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a word, a number, on/off, or [x, y, z] for velocity and spin. SI units (kg/m³, kg, m, m/s, rad/s); solver 0 is the scene's first solver.",
    ),
    ITEM,
];
const SOLVER_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "enable, start, end, substeps, iterations, gravity, seed, checkpoint or method.",
    ),
    jreq(
        "value",
        "any",
        "The new value; start and end take a frame or auto (the scene's time range), gravity [x, y, z] in m/s², method rapier or avbd.",
    ),
    jopt(
        "item",
        "integer",
        "The solver; default the selected one, else the scene's first.",
    ),
];

const CONSTRAINT_ADD_ARGS: &[JsonArg] = &[
    jopt(
        "type",
        "string",
        "fixed (glue), ball, hinge, slider or spring; default fixed.",
    ),
    jopt(
        "bodyA",
        "integer",
        "The body that moves; default the first selected body.",
    ),
    jopt(
        "bodyB",
        "integer",
        "The body it is held to; default the second selected body, else the world.",
    ),
];
const CONSTRAINT_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "type, bodyA, bodyB, limits, lower, upper, motor, motorSpeed, motorStrength, springEnd, restLength, stiffness, damping, breakForce, breakTorque or collide.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a word, a number, on/off, an item id (bodyB 0 or world: the world) or [x, y, z] for springEnd. SI units (rad or m, rad/s or m/s, N·m or N, N/m); breakForce and breakTorque none or 0 never break, restLength auto keeps the start distance.",
    ),
    jopt(
        "item",
        "integer",
        "The constraint; default the selected ones.",
    ),
];

const FORCE_ADD_ARGS: &[JsonArg] = &[
    jopt(
        "type",
        "string",
        "directional, wind, radial, newton, drag, vortex or turbulence; default directional.",
    ),
    jopt(
        "position",
        "array",
        "Where it goes, [x, y, z] in metres; default the middle of the selection, else the origin.",
    ),
];
const FORCE_SET_ARGS: &[JsonArg] = &[
    jreq(
        "attr",
        "string",
        "type, strength, ignoreMass, speed, softening, spinDrag, inward, frequency, octaves, seed, falloff, falloffSize, curve, invert, bodies or enable.",
    ),
    jreq(
        "value",
        "any",
        "The new value: a word, a number, on/off, [x, y, z] for falloffSize, a list of body item ids (or all) for bodies. SI units: strength in N (m/s² with ignoreMass; wind 1/s), speed m/s, sizes m.",
    ),
    jopt("item", "integer", "The force; default the selected ones."),
];

pub(super) const COMMANDS: &[Entry] = &[
    script("operandi.physics.makeDynamic", Items, "Makes the selected meshes and locators dynamic bodies the solver moves; adds a Dynamics Solver when the scene has none.")
        .on_editor(
            "Make the selected (or given) mesh and locator items dynamic rigid bodies, keeping the settings of items that already are bodies; adds a Dynamics Solver when the scene has none. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.makeDynamic"),
    script("operandi.physics.makeKinematic", Items, "Makes the selected items kinematic bodies: they follow their own animation and push dynamic bodies.")
        .on_editor(
            "Make the selected (or given) mesh and locator items kinematic rigid bodies: moved by their animation, never by the solver, pushing dynamic bodies. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.makeKinematic"),
    script("operandi.physics.makeCollider", Items, "Makes the selected items colliders: they never move and dynamic bodies hit them.")
        .on_editor(
            "Make the selected (or given) mesh and locator items static colliders that dynamic bodies hit. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.makeCollider"),
    script("operandi.physics.remove", Items, "Takes the physics body off the selected items.")
        .on_editor(
            "Remove the physics body from the selected (or given) items; they are ordinary items again. One undo step.",
            &[ITEM],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.remove"),
    script("operandi.physics.set", Items, "Sets one physics body setting on the selected bodies.")
        .on_editor(
            "Set one setting of the selected (or given) physics bodies. One undo step.",
            SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.set attr:shape value:box"),
    script("operandi.physics.solver.add", Items, "Adds a Dynamics Solver item.")
        .on_editor(
            "Add a Dynamics Solver item and select it. One undo step.",
            &[],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.solver.add"),
    script("operandi.physics.solver.set", Items, "Sets one setting of a Dynamics Solver.")
        .on_editor(
            "Set one setting of a Dynamics Solver. One undo step.",
            SOLVER_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.solver.set attr:substeps value:8"),
    script("operandi.physics.constraint.add", Items, "Adds a Dynamics Constraint between the two selected bodies, or one body and the world.")
        .on_editor(
            "Add a Dynamics Constraint (fixed, ball, hinge, slider or spring) joining body A to body B, or to the world when only one body is selected; it is placed between their centres with the world's axes (a hinge turns about its X axis) and selected. One undo step.",
            CONSTRAINT_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.constraint.add type:hinge"),
    script("operandi.physics.constraint.set", Items, "Sets one setting of the selected Dynamics Constraints.")
        .on_editor(
            "Set one setting of the selected (or given) Dynamics Constraints. One undo step.",
            CONSTRAINT_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.constraint.set attr:breakForce value:5000"),
    script("operandi.physics.glue", Items, "Glues the selected bodies that touch: a fixed constraint for each touching pair.")
        .on_editor(
            "Join every pair of the selected physics bodies whose bounding boxes touch (or are at most distance apart) with a fixed constraint; pairs glued already are skipped. One undo step.",
            &[jopt("distance", "number", "How far apart two bodies may be and still be glued, metres; default 0.001.")],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.glue"),
    script("operandi.physics.force.add", Items, "Adds a Dynamics Force (directional, wind, radial, newton, drag, vortex or turbulence) and selects it.")
        .on_editor(
            "Add a Dynamics Force of the given type at the middle of the selection (or position), its axis along world Y; it pushes every dynamic body of every solver until its falloff or body list says otherwise. One undo step.",
            FORCE_ADD_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.force.add type:wind"),
    script("operandi.physics.force.set", Items, "Sets one setting of the selected Dynamics Forces.")
        .on_editor(
            "Set one setting of the selected (or given) Dynamics Forces. One undo step.",
            FORCE_SET_ARGS,
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.force.set attr:falloff value:sphere"),
    script("operandi.physics.simulate", Items, "Simulates every Dynamics Solver to the end of its range (or to frame:). Not undoable; the scene isn't changed.")
        .on_editor(
            "Simulate every Dynamics Solver from its start to its last frame (or to frame), filling the simulation cache. The scene itself doesn't change and nothing is undone; the cache is saved beside the scene as <scene>.opsim.",
            &[jopt("frame", "integer", "Simulate up to this frame; default each solver's last.")],
            crate::physics_commands::run,
        )
        .side_effect()
        .operandi()
        .example("operandi.physics.simulate"),
    script("operandi.physics.clearCache", Items, "Clears every simulation cache: every frame is missing again. Not undoable.")
        .on_editor(
            "Forget every simulated frame of every Dynamics Solver; bodies show their setup poses until simulated again.",
            &[],
            crate::physics_commands::run,
        )
        .side_effect()
        .operandi()
        .example("operandi.physics.clearCache"),
    script("operandi.physics.bake", Items, "Bakes the simulated motion of the dynamic bodies into position and rotation keys; they turn kinematic.")
        .on_editor(
            "Write the cached motion of every dynamic body (or item) as thinned linear position and rotation keys, and make the baked bodies kinematic. One undo step. Simulate first.",
            &[jopt("item", "integer", "Only this body; default every dynamic body.")],
            crate::physics_commands::run,
        )
        .undo()
        .operandi()
        .example("operandi.physics.bake"),
    script("operandi.physics.query", Items, "Reads every Dynamics Solver and physics body, with the cache's state, as JSON (UIC-163).")
        .on_editor(
            "Read the Dynamics Solvers (settings, frame range, cache: valid, stale and missing frames, problems), every physics body's settings (goal included), every Dynamics Constraint (with whether it has broken by the current frame) and every Dynamics Force as JSON.",
            &[],
            crate::physics_commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.physics.query"),
    script("operandi.physics.events", Items, "Reads what happened in the simulated frames: impacts and broken constraints, as JSON.")
        .on_editor(
            "Read every event of the simulated frames of every Dynamics Solver: impacts (two bodies that start touching at least minImpulse hard, with the place) and constraints that broke, by solver and frame, as JSON.",
            &[jopt("minImpulse", "number", "Leave out impacts softer than this, N·s; default 1.")],
            crate::physics_commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.physics.events minImpulse:50"),
];
