## What's new

- **Make Elastic** (Animate > Dynamics > Materials) makes a soft solid
  that springs back to its shape: jelly, rubber (presets **Jelly** and
  **Rubber**).
- **Melting** on the Material Body tab: sand, snow, soil and elastic
  material can soften and flow when fire or hot smoke heats them past their
  **Melting Point**, and set again in their new shape when they cool. Each
  point's start temperature is its **temperature** value, which rules can
  also read and write.

## Build log

- Melting (PHYS-Q63, units and defaults are provisional):
  `operandi-physics/src/mpm_melt.rs` (solid share from temperature,
  Maxwell relaxation of the elastic stretches, viscous melt stress, heat
  exchange with the hottest smoke and conduction between points), wired in
  `mpm_material.rs`, `mpm_world.rs` and `stepper.rs`. Core:
  `physics/physics_continua_melting.rs` (settings, edits, scene-features
  checks), app: `items/physics_continua_melting_ui.rs`. MLS only; the
  adapter leaves melting out for liquids and Position Based bodies.
- New type `ContinuumKind::Elastic` maps to `MpmMaterial::Elastic`; it is
  last in `ContinuumKind::ALL` so the Type channel's older keys keep their
  meaning. Scene features `elastic_material` and `material_melting`.
- Tests: `mpm_melt_tests.rs` (6), core `tests/physics_continua_melting.rs`
  (6), `melting_defaults_are_the_solvers`. Not hand-checked in the app or
  rendered.
- Open: a hot body doesn't heat the material, the material doesn't heat
  the smoke, a molten skin under about two cells doesn't drip, no graphics
  card path.
