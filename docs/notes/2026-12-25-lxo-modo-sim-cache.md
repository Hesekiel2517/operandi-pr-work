## What's new

- **LXO import** brings in Modo Dynamics: rigid bodies, the Dynamics
  solver, Hinge, Point and Spring constraints and Linear, Wind, Radial,
  Drag, Vortex and Turbulence forces become Operandi physics items.
- A Modo scene saved with its simulation plays back exactly as Modo
  computed it, as position and rotation keys; its solver comes in
  switched off, and switching it on simulates in Operandi.

## Build log

- `lxo/sim_cache_import.rs` reads Modo's `BAKE` chunks (world position
  and rotation matrices per frame) into keys through `bake_track`; keyed
  bodies keep their own keys. Soft-body point caches are reported, not
  imported.
- `lxo/dynamics_import.rs` translates the `re…` body channels and the
  solver, constraint and force items. Numbers measured in Modo through
  its scripting bridge: forces act as strength × fps / physics rate N,
  Radial pulls in for a positive strength, a positive hinge angle turns
  Body B about -Z, density is kg/m³ and spring stiffness N/m, the Plane
  shape is endless through the item centre (here a 1 km box locator under
  the plane mesh). Wind and Vortex are approximated and reported.
- All mappings are provisional until the Modo Dynamics behaviour spec
  (PHYS-Q01). Not imported, reported: soft bodies, dynamic curves,
  shatter, compounds and glue, damping, stickiness, continuous impulses,
  other constraint types, Curve Force, falloffs, Newton.
- Tests in `tests/lxo_animation.rs`. Not checked in the app GUI.
