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

Setup, sent by core (`src/setup.rs`):

| Type | What |
|---|---|
| `SolverSettings` | frame range, frame rate, substeps, iterations, gravity, seed, checkpoint interval |
| `BodyDesc` | id, kind (dynamic / kinematic / static), mass or density, start pose and velocity, may sleep |
| `ColliderDesc` | shape (box, sphere, capsule), offset from its body, friction, restitution, margin, collision group |
| `KinematicTrack` | a kinematic body's pose per frame, evaluated by core; physics fills the substeps |
| `SimSetup` | all of the above, `validate()`, `setup_hash()` |

Results, handed back (`src/results.rs`):

| Type | What |
|---|---|
| `FrameState` | per body: pose, linear and angular velocity, asleep |
| `Contact` | touching body pairs at the end of a frame: point, normal, impulse |
| `CacheStatus` | per frame: valid, stale or missing |
| `Progress` | frames done and left, running, finished or cancelled (cancelled keeps the finished frames) |
| `DebugDraw` | lines, points and arrows, each with a kind (collider, contact, velocity, sleep) |

Room for later domains (points, meshes, volumes, an optional USD cache
folder): they arrive as new optional fields and new enum variants (the
shape and kind enums are `#[non_exhaustive]`), and as new chunk kinds in
`.opsim`, which readers skip when they don't know them. An optional field
left unset doesn't change `setup_hash()`.

## Calls

```rust
let mut sim = Simulation::new(setup)?;           // validates; caches the start frame
sim.advance_to(48, &cancel, |p| show(p))?;       // steps, checkpoints, cancellable
sim.frame(12);                                   // cached only (valid or stale), never steps
sim.update_setup(new_setup, from_frame)?;        // stale from there on
sim.cache_status();
sim.debug_draw(12, DebugDrawOptions::ALL);
sim.save(&path, solver_key)?;                    // or opsim::write_all for several solvers
Simulation::load(&path, solver_key, setup)?;     // another setup hash: all frames stale
sim.to_usda();                                   // transform time samples
```

`update_setup` keeps frames before `from_frame` valid only when nothing
but kinematic tracks (or the last frame) changed; any other change makes
every frame after the start stale. Stale frames stay visible until they
are simulated again. A run resumes from the nearest checkpoint (every
`checkpoint_interval` frames, plus one where a cancelled run stopped), and
a resumed run gives bit for bit the frames of a straight run.

The `Solver` trait (`src/solver.rs`: step a frame, snapshot, restore) is
internal; Rapier (`src/rapier_solver.rs`) is the only solver in stage 0.

## Headless runner

```bash
cargo run --release -p operandi-physics --bin operandi-physics-run -- crates/operandi-physics/setups/falling_shapes.json /tmp/sim
```

Reads a `SimSetup` as JSON, simulates the whole range and writes
`<name>.opsim` and `<name>.usda` (an Xform per body with translate and
orient time samples, colliders as Cube / Sphere / Capsule). Import the
`.usda` into Operandi to watch it.

## Tests

They run without a window or GPU. The crate doesn't depend on core, so
building it alone is fine here:

```bash
cargo test --locked -p operandi-physics
```

The many-body speed probe (400 tumbling cubes; target under 16 ms a frame)
is opt-in:

```bash
cargo test --release -p operandi-physics speed_probe -- --ignored --nocapture
```

## Licences

GPL-3.0-or-later. The stepper (`simulation.rs`) and cache (`cache.rs`) are
ported from aisPhysics (MIT, `LICENSES/MIT-aisPhysics.txt`). Rapier and
Parry are Apache-2.0. See `NOTICE` and `docs/DEPENDENCIES.md`.
