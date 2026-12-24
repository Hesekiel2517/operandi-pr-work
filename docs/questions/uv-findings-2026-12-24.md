# UV tools: questions from the AI skills testing (third list)

Today's behaviour stays until these are measured.

- **UVF-Q01 (open).** Pack UVs with several meshes of different item scales:
  are the pieces sized against each other in the scene, or each in its own
  mesh's units? Operandi compares them as seen in the scene
  (`uv_run.rs`, 2026-12-24).
- **UVF-Q02 (open).** UV Relax, Spring, 50 iterations on a cleanly unwrapped
  open cylinder: what is left of the strip? Ours evens every UV out towards
  its neighbours and keeps the island's spread, so a long strip collapses
  across its short side.
- **UVF-Q03 (open).** Radial Sweep with Sweep UVs set to V: are the polygons
  mirrored in the map? Ours swaps U and V, which mirrors them; U isn't
  mirrored.
- **UVF-Q04 (open).** Edge Bevel and Boolean on a mesh with a clean layout:
  what UVs do the new polygons get, and may they lie over their neighbours?
- **UVF-Q05 (open).** Create UV Map, Cylindrical and Spherical: what happens
  to a cylinder's end caps? Ours projects them like the sides, so they have
  no area in the map.
- **UVF-Q06 (open).** Curve Sweep: does it make UVs, and along which
  direction?
- **UVF-Q07 (open).** Transform UV Map's tile U, V and W: what do they do to
  the UVs, and round which point? Kept, not built (MOQ-26).
- **UVF-Q08 (open).** Pack UVs as a mesh operation with Orient on: its saved
  Direction starts at 0 (Horizontal), the command's at Auto. Ours packs as
  Auto and doesn't show Direction.
