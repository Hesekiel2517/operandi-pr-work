# Fire: Flame Life

- **PHYS-Q62 (open).** Fire Flame Life, beyond the handoff spec (asked for
  by Leo, 2026-12-23, to bring the match clip's flame towards his reference
  stills): a Smoke Domain's **Flame Life** (`SmokeDomain::flame_life`,
  `FireSettings::flame_life`, seconds, 0 to 10, 0 off). With it the flame
  channel is no longer only the step's burning (fuel burned a second) but a
  field the air carries like smoke: each step keeps e^(−h/life) of the flame
  carried into a voxel and adds 1 − e^(−h/life) of the step's burning, so a
  voxel that keeps burning at one rate comes to a flame of that rate, and a
  flame carried away fades to 1/e over the life. Expansion still reads the
  step's burning, so heat, smoke, fuel and air are bit for bit those without
  it; only the flame (and what renders from it) changes. Negative values the
  carrying can leave are dropped, and a flame below the smoke's cut-off is
  gone. It needs its own scene file version
  (`scene-features/flame_life.feature`) when it isn't 0 and a source has
  fuel. Name, range and the exponential fade are Operandi's own; no
  reference behaviour is measured. Not covered: a flame that cools with the
  heat it carries (the flame fades by time alone), colour that changes over
  its life.
