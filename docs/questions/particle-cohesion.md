# Particles that stick to each other

- **PHYS-Q72 (open).** Particles that stick to each other, beyond the
  handoff spec (asked for by Leo, 2026-12-25, for foam that stacks into a
  head, as one of the general building blocks for his test scenes): a
  particle's **cohesion** value, in pascals like sand's (PHYS-Q44), works
  in a Particles item with Keep Apart. Each substep, before Keep Apart,
  every pair of free particles of the same system closer than 1.25 times
  the sum of their radii is pulled together with `c · π r²` newtons
  (`c` the mean of the pair's cohesion, `r` the smaller radius), never
  faster than closes the gap in that substep; with that pull as the load,
  the system's Friction holds the pair against sliding (Coulomb). The
  velocity change also moves the pair in that substep. Asleep and stuck
  particles hold others but don't move. Pairs go in index order, so runs
  repeat bit for bit (`operandi-physics/src/particle_cohesion.rs`).
  Without Keep Apart, or without any particle above 0, nothing changes.
  The reach (0.25), the mean of the pair and the unit are Operandi's own;
  no reference behaviour is measured. Not covered: sticking between
  different Particles items or to bodies, cloth or material (`stick`
  holds particles on bodies), bonds that break under a load, cohesion on
  the graphics card (Keep Apart already keeps a system on the processor).
