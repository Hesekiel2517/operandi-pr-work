# Smoke Flow: smoke that pushes things

- **PHYS-Q50 (open).** Smoke that pushes elements, beyond the handoff spec
  (asked for by Leo, 2026-12-22, plan section 10, for sparks and ash riding
  a flame, steam over popcorn, a jet blowing cloth and sand): a Dynamics
  Force of type **Smoke Flow** (`ForceType::Flow`, `attr:type value:flow`,
  `attr:domain value:<Smoke Domain>`; `ForceKind::Flow { domain }`) pulls
  each element's velocity towards the velocity of the domain's air where
  the element is, as Wind pulls towards a fixed speed, taken exactly over
  each substep (`Δv = (1 − e^(−strength·h)) (air − v)`) so it never
  overshoots. It reads the smoke of the frame before (every solver steps
  before the smoke). Outside the domain's grid it does nothing; inside it,
  where no smoke box is, the air is still. Particles, cloth points,
  material points and liquid voxels read it where they are each substep; a
  dynamic body reads it once a frame, as the mean of the air one voxel
  beyond its reach on either side along each axis when the domain's air
  goes round bodies (`collide`, the default: the voxels inside a body move
  with it), at its centre of mass otherwise. The smoke isn't pushed by its
  own air, and isn't pushed back by what it moves (one way): cloth,
  particles, material and liquid a domain's Flow force may push (its body
  list, or all) don't turn that domain's voxels solid or stir them
  (`smoke_matter.rs`), so they read the free air instead of a wall that
  moves with themselves. Elements with a Flow force step on the processor.
  Falloff, body lists and Scale by Value work as for every force. It needs
  its own scene file version (`scene-features/flow_force.feature`). Code in
  `operandi-physics/src/forces.rs` (`ForceKind::Flow`), `smoke_world.rs`
  (`flow`, `air_around`). Every name and the timing are Operandi's own; no
  reference behaviour is measured. Not covered: the smoke feeling what
  moves in it (two-way), cloth aerodynamics against the moving air (the
  pull is per point), drag that depends on a body's shape or a particle's
  size.
