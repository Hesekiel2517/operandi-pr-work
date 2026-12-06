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
            "Read the Dynamics Solvers (settings, frame range, cache: valid, stale and missing frames, problems) and every physics body's settings as JSON.",
            &[],
            crate::physics_commands::run,
        )
        .query()
        .quiet()
        .operandi()
        .example("operandi.physics.query"),
];
