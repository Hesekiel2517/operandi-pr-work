# Fire: Flame Life and Flame Speed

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
- **PHYS-Q66 (open).** Fire Flame Speed, beyond the handoff spec (found by
  the test scenes, 2026-12-24: a gas layer lit at one end burnt only where
  it was lit; part of Leo's ask to bring fire to his reference stills): a
  Smoke Domain's **Flame Speed** (`SmokeDomain::flame_speed`,
  `FireSettings::flame_speed`, m/s, 0 to 20, 0 off). The solver had no way
  for a flame to light fuel beside it except the hot air, which rises away
  from a flat layer. With it, each step a fuel voxel (fuel at least 1e-4)
  that is below the ignition temperature and doesn't burn, next to one that
  burns (any of its 26 neighbours, gap = voxel size × √steps), is heated by
  1.1 × ignition × speed × h / gap, up to 1.1 × ignition, so cold fuel a
  voxel from the flame catches in about gap / speed seconds and the front
  moves at about that speed (the spread of a level-set flame front, Nguyen,
  Fedkiw and Jensen 2002, done on the fuel itself). The 10 % past ignition
  is because heating to ignition exactly left the fuel just short of it
  after the step's cooling and carrying. Measured: 0.5 m/s runs about
  0.44 m/s on a 1 cm grid. It needs its own scene file version
  (`scene-features/flame_speed.feature`) when it isn't 0 and a source has
  fuel. Name, range and the heating rule are Operandi's own; no reference
  behaviour is measured. Not covered: a speed that changes with how rich
  the fuel is, the wind or the pressure, or flame that runs over solid
  surfaces (only fuel in the air burns on).
