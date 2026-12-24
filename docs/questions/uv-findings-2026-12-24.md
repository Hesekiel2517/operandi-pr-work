# UV tools: questions from the AI skills testing (third list)

Measured 2026-12-24. "To build" means today's behaviour differs and stays
until its own pull request.

- **UVF-Q01 (answered).** Pack UVs with several meshes sizes each in its own
  mesh's units; item scale doesn't count. Built.
- **UVF-Q02 (answered, to build).** UV Relax, Spring, shrinks the whole island
  and doesn't scale it back to its old spread; Boundary Locked keeps the
  outline. Ours keeps the spread.
- **UVF-Q03 (answered).** Radial Sweep with Sweep UVs set to V swaps U and V,
  which mirrors every polygon. Ours matches.
- **UVF-Q04 (answered, to build).** Edge Bevel's new polygons fill the gap
  both faces give up; at a seam they stay joined to one face and may lie over
  a neighbour. Boolean's old faces keep their UVs; the cut walls carry the
  cutter's UVs from the map of the same name, or else the UVs of the hole's
  rims. Not measured as mesh operations.
- **UVF-Q05 (answered).** A cylinder's plain end caps have no area in a
  Cylindrical or Spherical projection. Ours matches.
- **UVF-Q06 (answered, to build).** Curve Sweep always makes UVs, in the map
  its step names ("Texture" at first; none when empty).
- **UVF-Q07 (answered, to build).** Transform UV Map adds the offset,
  multiplies by tile round (0, 0) (0 counts as 1), then rotates. Tile W does
  nothing.
- **UVF-Q08 (answered).** The Pack UVs step starts with Orient off and
  Direction Auto. Direction only matters with Orient on. Ours packs as Auto;
  the field is still to show.
