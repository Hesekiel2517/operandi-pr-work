## What's new

- **Ocean**: a Mesh Stack deformer that turns a flat mesh into open sea
  with swell, wind waves, sharp crests and foam, moving with time. The
  foam can linger and drift, and goes to a weight map for materials.
- **Water force**: floats dynamic bodies on flat water or on an Ocean's
  waves. Light bodies ride high, heavy ones sit low, denser ones sink, and
  the water carries them along.

## Build log

- Ocean spectrum in `operandi-physics/src/ocean/` (own module, no solver
  dependency): Tessendorf FFT tiles with JONSWAP / Pierson-Moskowitz / TMA,
  Donelan-Banner spreading with a swell term, depth dispersion, up to 4
  cascades handing over bands, loop quantisation, choppy displacement and
  Jacobian foam. Shared with Shallow Water: `water_surface.rs`
  (`WaterSurface`, `WaterSample`, `WaterSpan`) and `foam_field.rs`.
- Floating is a registered solver world (`water_float.rs`,
  `water_float_world.rs`, kind `float`, stage `Last`) that pushes bodies
  through a substep hook (force and torque per sample point inside the
  collider shape). It floats on flat water, an ocean description, or any
  other world's water grid. Builds on the solver interface (PR 2451).
- Core: `physics/physics_ocean.rs` (op `physics.ocean`, world-space sea,
  lasting foam stepped from five half-lives back),
  `physics/physics_water_adapter.rs`, `ForceType::Water` with new optional
  saved fields (`scene-features/water_force.feature`), menu entry, rows.
- Tests: `ocean_tests.rs` (12), `water_float_tests.rs` (18, both solvers),
  `tests/physics_ocean.rs` (5). Pictures were rendered headless, not in the
  app. Not hand-checked in the GUI. Open names: `docs/questions/ocean.md`.
