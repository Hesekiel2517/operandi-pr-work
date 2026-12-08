# The Python Mesh Op script API

A script defines `run(mesh, channels)` at its top level. Operandi calls it
with the mesh below the op and the op's channels, and uses what it returns:

- a `Mesh`: it replaces the mesh below;
- `None`: the `mesh` it was given, with the script's edits.

Same polygons in the same order (only points moved) = a deformer: UVs,
maps, materials and everything else on the mesh stay, and falloffs under
the op fade the move.

## Mesh

| Name | What it is |
|---|---|
| `points` | list of `(x, y, z)`, metres, item space, Y up |
| `polygons` | list of point-index lists; the front is the side the points run anticlockwise round |
| `materials` | one material tag per polygon (`""` = the first input polygon's, or Default) |
| `parts` | one part name or `None` per polygon |
| `kinds` | one kind per polygon: `face`, `subdiv`, `catmull_clark`, `patch`, `line`, `curve`, `bspline`, `bezier`, and `closed_line`, `closed_curve`, ... |
| `weights` | `{map: {point: weight}}` (sparse) |
| `colors` | `{map: {point: (r, g, b, a)}}` (linear 0-1; `(r, g, b)` is taken too) |
| `morphs` | `{map: {point: (dx, dy, dz)}}` (relative offsets) |
| `uvs` | `{map: [per polygon: [(u, v) per corner] or None]}` |
| `creases` | `{(a, b): weight}` edge weights (subdivision creases), `a < b` |
| `selected` | the polygons the op's Selection picked, or `None` (whole mesh); read only |
| `falloff` | a weight 0-1 per point from the op's Falloffs, or `None`; read only |

Methods: `Mesh()` (empty), `add_point(x, y, z)` / `add_point((x, y, z))`
and `add_polygon([i, j, k], material=None, kind="face", part=None)` return
the new index; `copy()`, `selection()` (selected polygons, or all),
`polygon_center(i)`, `polygon_normal(i)`, `point_normals()`, `lines()`
(the point lists of line and curve polygons; a closed one repeats its first
point).

## Other names

- `channels`: the op's user channels by name; vectors as `(x, y, z)`.
- `inputs`: a list of `Mesh`, one per item linked under the op's Inputs,
  already in this item's space, each with `.name` and `.item`.
- `scene_time`: the scene time in seconds (an op that reads it re-runs when
  the time changes).
- `print()`: shows on the op's row (`pymeshop_get` → `printed`).
- `math` is there without importing it.

A map you leave as it was keeps the mesh's own data; one you change
replaces it; one you delete (`del mesh.weights["x"]`) is removed.
