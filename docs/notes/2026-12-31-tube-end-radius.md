## What's new

- **Tube** has **Taper** and **End Radius**, so a tube can go from thick to
  thin along its path: horns, vines, branches, tentacles. An **End Radius**
  of 0 closes it to a point.

## Build log

- Tube start and end radius (#1460, asked on Discord; the maintainer's go,
  2026-12-31, branch tube-end-radius). Our own option, not a measured one;
  with Taper off the tube is the same as before. The taper runs over the
  curve's real length, not the number of points, and multiplies the
  profile. A closed tube ignores it. `primitives/shapes.rs` `ring_radii`.
  Tests: `taper_*` in `tests/tube_profile.rs`,
  `tube_end_radius_from_the_panel`. Also dropped the panel's old line
  saying profiles aren't available.
