<!-- help-ids: Boolean, poly.boolean, Solid Drill, poly.solidDrill, Axis Drill, poly.drill, curve.boolean ; template: tool ; since: 0.1.0 -->
# Booleans and drills

**Boolean** combines the active mesh with other meshes; the drills cut the shape of one mesh into another.

![The Boolean dialog: a slab selected, with a small cube as the driver mesh](../images/boolean.png)

## The commands

| Button | What it does |
|---|---|
| **Boolean...** | **Union**, **Intersect**, **Subtract** or **Add** the active mesh with the driver meshes. |
| **Solid Drill...** | Cuts the active mesh's polygons where a closed driver passes through them. |
| **Axis Drill...** | Cuts the active mesh's polygons with the driver's outline pushed straight along an axis. |
| **Curve Boolean...** | Slices, unites, intersects or subtracts the selected curves with the other curves. |

## How to use

1. Select the mesh to change in the **Items list**.
2. Keep the other mesh (the *driver*) visible but not selected: it is the
   background mesh.
3. Click the command on the **Edit** tool tab, set the options and click
   **OK**.

## Boolean options

| Name | What it does | Default |
|---|---|---|
| **Operation** | **Union**, **Intersect**, **Subtract** or **Add**. | Union |
| **Drive Mesh** | Which meshes drive the boolean: the **Background** meshes, or one item (**Surface Item**). | Background |
| **Include Children** | Also uses the driver's child items. | Off |

**Subtract** and **Intersect** can cut separate closed islands in the active mesh even when those islands overlap or touch. Each island stays independent through the cut.

A polygon that isn't flat is cut into flat pieces, one for each way it faces, so the result keeps the shape and can be cut again. A flat polygon stays one polygon for each piece.

## Curve Boolean

Select the curve to change in **Polygon mode**. The other curves in the same mesh cut it and stay as they are.

| Name | What it does | Default |
|---|---|---|
| **Operation** | **Slice** adds a point at each crossing. **Union**, **Intersect** and **Subtract** combine the curves. | Slice |
| **Axis** | The direction the curves are looked at from. **Auto** takes the plane they are drawn in. | Auto |
| **Clip** | Keeps only the selected curves' own pieces, left open. For closed curves. | Off |
| **Merge Curves** | Joins the pieces of closed curves into closed outlines. | On |
| **Trim Open Curves** | Cuts the loose ends of open curves off. Turn **Merge Curves** off with it. | Off |
| **Self Intersection** | With **Slice**, also adds a point where a selected curve crosses itself. It then needs no other curve. | Off |

An open curve works too, against one closed curve or one other open curve. For a line across a square:

| Operation | Line selected | Square selected |
|---|---|---|
| **Slice** | The line, with a point at each crossing. | The square, with a point at each crossing. |
| **Union** | The line's parts outside, and a second square with points on top of the first. | The square with points, and a copy of the line's parts outside. |
| **Intersect** | The line's part inside. | A copy of the line's part inside. |
| **Subtract** | The line's parts outside. | The square with points, and a copy of the line's part inside. |

A line never cuts the square into pieces. Two open curves that cross each get a point there; **Intersect** removes the selected one.

Open curves have to be straight-sided: [Freeze](freeze.md) a smooth one first. With an open curve, select one curve and keep just one other in the mesh. A curve that runs along a side of the other one can't be cut yet.

## Subdivision and Catmull-Clark meshes

- **The command** works on the mesh's own points and leaves plain polygons, so a smoothed mesh goes back to its blocky shape. To cut the smooth shape, [Freeze](freeze.md) the mesh first.
- **The Boolean step** in a [Mesh Stack](../panels/mesh-stack-tool-steps.md) keeps the mesh smoothed. The cut walls join in, with a hard edge all round each one, so they stay flat and meet the smooth surface without a gap.

## Texture coordinates

The mesh's own polygons keep their UVs, and a hole's corners get the UVs that belong to their place. The walls of a cut carry the driver's UVs when it has a map of the same name. If it has none, the walls of a hole that goes right through take the UVs of its two rims, so they stretch across the map: give the driver UVs, or map the walls again afterwards.

## Related

- [Edit tab](index.md)
