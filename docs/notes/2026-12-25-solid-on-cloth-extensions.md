## What's new

- Solid soft bodies now run as a cloth extension, so they can later move into a kit with the other special solvers. Nothing changes in the app or in files.

## Build log

- Physics: the solid is extension kind `solid` (`solid_extension.rs`): `prepare` fills the cloth (`solid_fill::fill_cloth`), `masses`, `extra_edges`, `replaces_springs`, `cut`, VBD energy through `vbd_point`, `reach`, `moved` and Chebyshev, XPBD through `after_constraints`. `ClothDesc::solid` is gone; core lists `SolidDesc::extension()` in `ClothDesc::extensions` (`physics_cloth_adapter.rs`). `SolidTets` lost its own VBD hook (`cloth_vbd::PointEnergy`) for `block`, `turned` and `reach_of`.
- The cloth extension point gained three default-off hooks, all generic: `driven(stiffness, rest_scale)` (the cloth's values for the frame), `carried()` with `touches_bodies(i)` (points carried on four others are held, placed after the constraints and collide through their carriers; points that don't touch bodies skip body contacts, triangles and lines included), and `displaced()` (liquid lifts by volume, `solid_float.rs`, in place of the sheet's lift). The cloth world keeps what they ask in `ClothRun::extras`, `None` for a cloth whose extensions ask nothing, so a plain cloth takes none of the new paths.
- The VBD fix of PR 2450 (inertia from the inverse mass) is applied again here, so `cloth_vbd::Step` has no `mass`.
- Tests: `test_tug` gained a case per hook; `cloth_extension_tests.rs` `an_extension_follows_the_cloths_stiffness_value`, `a_carried_point_rides_on_its_carriers`, `a_point_that_touches_no_bodies_falls_through_them`, `liquid_lifts_a_cloth_by_the_volume_its_points_displace`. All solid tests pass unchanged apart from building the solid as an extension.
- Points a cage carries stop at a Mesh collider they would have crossed in
  one substep, like a cloth's own points (#2516): `cloth_world.rs`
  `collide_carried`. Test: `a_fast_caged_ball_stops_on_a_thin_mesh_floor`.
- A caged body dropped straight down no longer wanders off to one side as it
  bounces: every other cube of the cage is mirrored (`solid_fill.rs`), and
  points that land together share the push (`cloth_carried.rs`, split out of
  `cloth_world.rs`). In the drop scene a rubber ball ended 0.56 m to the side
  after three seconds, now 0.09 m. A small drift stays. Test:
  `a_caged_ball_dropped_straight_bounces_straight`.
