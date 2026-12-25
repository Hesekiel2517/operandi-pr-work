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

### Wakes (bow waves, wakes, splashes)

- A Water force has a **Wake** switch with Wake Size, Wake Cell and Wake Damping (commands `wake`, `wakeSize`, `wakeCell`, `wakeDamping`; saved only when on). The floating bodies push water aside; the change in what they hold down each step makes linear deep-water waves on a square grid around the force (`operandi-physics/src/water_wake.rs`).
- Each wave mode is stepped exactly (`h' = 2d·cos(ωΔt)·h − d²·h₋`, ω = √(g|k|)) with the ocean's FFT, so waves of every length run at their right speed whatever the step; a sponge border lets them leave.
- One-way: bodies make the wake but don't feel it. Two-way coupling fed back on itself (a resting box grew a 0.4 m swell); left out until there's a stable scheme.
- The wake rides the float world's grid (`wake`, `wake_before`, `wake_held`, `water_height` = sea + wake, so other solvers can read it as a water surface). The runtime copies it into `Scene::water_wakes`; the Ocean op reads the wake of each Water force on its item (part of its cache key) and adds it to the waves.
- Tests: `water_wake_tests.rs` (deep-water speed, a gliding body leaves a wake, a resting body leaves calm water, the same run twice matches, bad settings refused) and `a_wake_shows_on_the_sea_it_floats_on`.
