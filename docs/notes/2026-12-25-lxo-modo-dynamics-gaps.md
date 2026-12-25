## What's new

- Rigid bodies get **Linear Damping**, **Angular Damping** and **Gravity
  Scale**: motion and spin can die away as in air, and a body can float
  or feel only part of gravity.
- **LXO import** brings Modo's damping and Affected by Gravity across, and
  Modo soft bodies come in as Soft Bodies.

## Build log

- Body damping and gravity scale (`physics_items.rs`, scene features
  `body_damping`, `body_gravity_scale`): `BodyDesc` fields applied by
  Rapier (its own damping and gravity scale) and AVBD (velocities divided
  by 1 + step × damping, per-body gravity). Channels
  `bodyLinearDamping`, `bodyAngularDamping`, `bodyGravityScale`; command
  attributes `linearDamping`, `angularDamping`, `gravityScale`. Tests:
  `body_damping_tests` (both solvers).
- `lxo/dynamics_import.rs`: Modo's damping read as Bullet's share per
  second, -ln(1 - d); on a Modo-simulated check scene two springs now
  swing as in Modo's cache to 3 decimals over 90 frames.
- `lxo/soft_body_import.rs`: soft bodies as Cloth soft bodies; Bullet's
  stiffness shares, pressure, Pose Match and drag are mapped roughly
  (reported as approximated, not measured). Modo's per-frame soft-body
  point cache is still not imported (no scene-embedded point cache).
- Test: `modo_damping_gravity_and_soft_bodies_come_in`. Not checked in
  the app GUI.
