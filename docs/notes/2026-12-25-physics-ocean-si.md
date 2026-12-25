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
  app. Open names: `docs/questions/ocean.md`.
- Clicked through in a cloud build (Linux, software Vulkan): Ocean in Add
  Operator > Deformers, its panel, waves in the viewport, Add Water Force
  picks the selected sea, boxes float and tip in a storm. Found there: the
  Water force showed Ignore Mass, Falloff and Scale by Value, which do
  nothing for it; now hidden (`a_water_force_shows_only_rows_that_work`).
- Slow motion: the float world reads the sea at the scene's time, as the
  op shows it, with the water's velocity scaled to simulated time
  (`in_slow_motion_it_rides_the_shown_sea`). Motion blur needs nothing new:
  the op is evaluated across the shutter
  (`motion_blur_sees_the_waves_move_across_the_shutter`).
- Shallow Water lifts its own bodies, so a Water force only floats on an
  Ocean item (agreed with the Shallow Water branch).
