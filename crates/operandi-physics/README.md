# operandi-physics

Operandi's physics: the plain-data interface between core and the
solvers, a Rapier rigid-body solver, the stepper with checkpoints, the
`.opsim` cache file, debug drawing and a headless runner.

The crate knows nothing of Operandi's scene. Core turns the scene into a
`SimSetup`, hands it over, and turns the answers back into poses, keys and
overlays. Nothing in Operandi links this crate yet: after the feature
freeze core puts it behind a `physics` feature (on by default) and builds
its half (items, commands, timeline, files, the scene adapter).

Built from Jason's physics handoff spec (2 Dec 2026), stage 0. **All
names are provisional** until the Dynamics behaviour spec lands.

## The interface (the contract)

Ground rules: plain data (`[f32; 3]`, quaternions `[x, y, z, w]`), SI
units, no scale (core bakes scale into collider sizes), a stable `BodyId`
per item and always `BodyId` order, whole frames at an exact frame rate
`num / den`. Physics never calls back into core during a step.

Setup, sent by core:

| Type | What |
|---|---|
| `SolverSettings` | frame range, frame rate, substeps, iterations, gravity, seed, checkpoint interval |
| `BodyDesc` | id, kind (dynamic / kinematic / static), mass or density, start pose and velocity, may sleep |
| `ColliderDesc` | shape (box, sphere, capsule), offset from its body, friction, restitution, margin, collision group |
| `KinematicTrack` | a kinematic body's pose per frame, evaluated by core; physics fills the substeps |
| `SimSetup` | all of the above, `validate()`, `setup_hash()` |

Results, handed back:

| Type | What |
|---|---|
| `FrameState` | per body: pose, linear and angular velocity, asleep |
| `CacheStatus` | per frame: valid, stale or missing |
| `Progress` | frames done and left, finished or cancelled (cancelled keeps the finished frames) |
| `DebugDraw` | lines, points and arrows, each with a kind (collider, contact, velocity, sleep) |

Room for later domains (points, meshes, volumes, an optional USD cache
folder): they arrive as new optional fields and new enum variants (the
shape and kind enums are `#[non_exhaustive]`), and as new chunk kinds in
`.opsim`, which readers skip when they don't know them. Adding an optional
field doesn't change `setup_hash()` while it is unset.

## Calls

```rust
let mut sim = Simulation::new(setup)?;          // validates, normalises
sim.advance_to(48, &cancel, |p| show(p))?;      // steps, keeps checkpoints
sim.frame(12);                                  // cached only, never steps
sim.update_setup(new_setup, from_frame)?;       // stale from there on
sim.cache_status();
sim.debug_draw(12, DebugDrawOptions::ALL);
sim.save(path, solver_key)?;                    // .opsim beside the scene
Simulation::load(path, solver_key, setup)?;     // other hash => all stale
```

## Building and testing

The tests run without a window or GPU:

```bash
cargo test --locked --workspace -- operandi_physics
```
