# LXO import: Modo Dynamics

What the LXO importer (`lxo/dynamics_import.rs`, `lxo/sim_cache_import.rs`)
takes from a Modo scene's dynamics, and where each rule comes from. Every
measurement was made on 2026-12-25 in Modo 17.1 through its public
scripting interface, on scenes built for it (no SDK source, no Foundry
material): the bodies were simulated and their cached positions read back
channel by channel. The scenes are `modo_dynamics_checks.lxo` and
`modo_dynamics_test_simulated.lxo` (Leo's project files, not committed).
Unless a line says otherwise: 30 fps, gravity off for force tests, balls of
1 kg and 4 kg, 1 s of simulation.

## Measured (answered)

- **LXOD-Q01 (answered 2026-12-25, measured).** Modo's cached result: a
  `BAKE` chunk per item and channel (item reference, sample count, first
  sample's time in s, samples per second, channel, type, samples). Rigid
  bodies: `wposMatrix` and `wrotMatrix`, a 4×4 matrix per sample, row by
  row with the position last; the first sample is one frame after the
  simulation start. Played back as keys, checked against Modo at frames
  30, 60 and 90 to 3 decimals.
- **LXOD-Q02 (answered 2026-12-25, measured).** Units: a 0.2 m cube of
  density 1000 on a spring of stiffness 100 and rest length 0.5 settles
  at 1.70 m (1.715 predicted for kg/m³ and N/m); a 2 kg Local Mass cube
  at 2.31 (2.304 predicted). Density is kg/m³, mass kg, spring stiffness
  N/m.
- **LXOD-Q03 (answered 2026-12-25, measured).** Hinge: limits are stored
  in radians; with limits 0..30° the free body falls to -30° about +Z and
  with -30..0° it stays at 0, so a positive angle turns Body B about the
  hinge's -Z. Operandi's hinge turns about X, turned onto -Z. An Operandi
  run of the same scene ends at (0.933, 2.750) turned -30°, Modo at
  (0.933, 2.749) turned -30°.
- **LXOD-Q04 (answered 2026-12-25, measured).** Constraint bodies: ordinal
  0 of the `dynamic` link is Body A, 1 Body B, and Body B is the one that
  moves from the constraint's place (the pendulum above).
- **LXOD-Q05 (answered 2026-12-25, measured).** Linear force: pushes along
  the item's +Y, turning with its own and its parent's rotation (a parent
  turned 90° about Z pushes along -X); a force in newtons (the 4 kg ball
  moves a quarter as far); it acts as strength × frame rate / physics rate
  (strength 1 at physics rate 60, 120, 240: 0.5, 0.254, 0.128 m/s²;
  strength 0.5 and 10 scale linearly).
- **LXOD-Q06 (answered 2026-12-25, measured).** Radial force: a positive
  strength pulls in, the same at every distance, with the same step
  scaling as Linear. Operandi's Radial pushes out for a positive strength,
  so the sign is turned round.
- **LXOD-Q07 (answered 2026-12-25, measured).** Impulse On Wake: a body
  with impulse 3 leaves at 3 m/s whatever its mass, so it is a start
  velocity.
- **LXOD-Q08 (answered 2026-12-25, measured).** Plane collision shape:
  endless, through the item's centre, at right angles to its Y axis (a
  ball dropped beside a 1 m plane mesh lands on the plane's height; a
  plane tilted 30° makes it roll downhill).
- **LXOD-Q09 (answered 2026-12-25, measured).** Solver: Physics Rate is
  steps per second (the force scaling above follows it); it becomes
  substeps = physics rate / frame rate.
- **LXOD-Q10 (answered 2026-12-25, measured).** Newton force: no effect
  on rigid bodies; not imported.

- **LXOD-Q19 (answered 2026-12-25, measured).** Linear and Angular
  Damping act as Bullet's: velocity × (1 - d) per second. Read as
  Operandi's damping rate -ln(1 - d), the two springs of
  `modo_dynamics_checks.lxo` (Modo's usual damping 0.04 and 0.1) swing as
  in Modo's cache at frames 30, 60 and 90 to 3 mm (density spring
  1.235/1.970/1.604 against 1.232/1.971/1.605, mass spring
  2.372/2.312/2.296 against 2.373/2.311/2.296).
- **LXOD-Q20 (answered 2026-12-25, measured).** A soft body's cached
  points: a `BAKE` of channel `mesh`, type `tgroup`, no samples of its
  own, then per sample `3GRP` (1 group, the sample number with the top
  bit set, 0), `3SRF` (point count, 0, 1, 0, 0) and `VRTS` (the points
  in the item's own space as 32-bit floats, in the mesh's point order).
  Played as an embedded point cache; the cube of
  `modo_dynamics_test_simulated.lxo` falls and settles as in Modo.

## Not measured (open; left out and listed in the import report)

- **LXOD-Q11 (open).** Wind (along +Y, depends on mass, one reading only),
  Drag (one reading on a 1 kg body), Vortex (grows with distance from its
  axis, Operandi's doesn't) and Turbulence: not imported.
- **LXOD-Q12 (open, needs a yes as a stated difference).** Operandi has no
  endless collision shape: a Plane becomes a 1 km box locator under the
  plane mesh, its top face on the plane. A Mesh shape on a moving body
  becomes a convex hull (Operandi moves only convex shapes). Both are
  imported and named in the report as approximated until Jason says yes
  or no.
- **LXOD-Q13 (open).** Constraint Stress Break (units) and the hinge motor
  (units and direction): not imported.
- **LXOD-Q14 (open).** Torque impulse: not imported.
- **LXOD-Q15 (open).** Wake rules other than Start: not imported (the body
  starts awake).
- **LXOD-Q16 (open).** Constraints under a parent (forces under a parent
  were measured): not imported.
- **LXOD-Q17 (open).** Friction and Bounce are copied as the same 0-1
  shares (Modo's documentation: friction 0 to 1, bounce as a percentage),
  not measured against Operandi's contact model.
- **LXOD-Q18 (open).** Not read at all yet: soft bodies' settings (their
  cached points play, Q20), dynamic curves, shatter, compounds and glue,
  stickiness, Affected by Gravity (Operandi has Gravity Scale now),
  continuous impulses, Slider and the other constraint types, Curve Force,
  falloffs.
