<!-- help-ids: Boolean, poly.boolean, Solid Drill, poly.solidDrill, Axis Drill, poly.drill, curve.boolean ; template: tool ; since: 0.1.0 -->
# Booleans and drills

**Boolean** combines the active mesh with other meshes; the drills cut the shape of one mesh into another.

![The Boolean dialog: a slab selected, with a small cube as the driver mesh](../images/boolean.png)

## The commands

| Button | What it does |
|---|---|
| **Boolean...** | **Union**, **Intersect**, **Subtract** or **Add** the active mesh with the driver meshes, or join its own overlapping pieces with **Union All**. |
| **Solid Drill...** | Cuts the active mesh's polygons where a closed driver passes through them. |
| **Axis Drill...** | Cuts the active mesh's polygons with the driver's outline pushed straight along an axis. |
| **Curve Boolean...** | Slices, unites, intersects or subtracts the selected closed curves with the other curves. |

## How to use

1. Select the mesh to change in the **Items list**.
2. Keep the other mesh (the *driver*) visible but not selected: it is the
   background mesh.
3. Click the command on the **Edit** tool tab, set the options and click
   **OK**.

## Boolean options

| Name | What it does | Default |
|---|---|---|
| **Operation** | **Union**, **Intersect**, **Subtract**, **Add** or **Union All**. | Union |
| **Drive Mesh** | Which meshes drive the boolean: the **Background** meshes, the mesh you picked last (**Last Selected**), or one item (**Specific Surface Item**, chosen in **Surface Item**). | Background |
| **Include Children** | Also uses the driver's child items. | Off |

### Union All

**Union All** joins the overlapping pieces inside one mesh into one clean
skin, and removes everything that ends up inside. It needs no driver, so the
other options are greyed out.

- With one mesh selected, its own pieces are joined. Other meshes aren't used.
- With several meshes selected, all of them are joined into the one you
  picked first. The others stay as they were.
- Where two sides lie on each other, the piece that comes first in the mesh
  keeps its material.
- Subdivision, Catmull-Clark and plain polygons each stay what they are. The
  mesh's own points are joined, not the smooth shape you see.
- Every piece must be closed. A single piece that passes through itself can't
  be joined.

### Last Selected

With several meshes selected, the one you picked **last** cuts each of the
others, and stays as it was. Pick the mesh to change first, then
Shift+click the cutter.

With only one mesh selected, select polygons on it: the pieces they belong to
cut the rest of the mesh.

### Cut only some pieces

A mesh can hold several separate pieces. Select a polygon on each piece that
should take part, in **Polygons** mode; the other pieces stay as they are.
With nothing selected, all of them take part.

- With **Last Selected** or **Union All** and several meshes selected, this
  counts for all of them together: a mesh without selected polygons isn't cut
  or joined.
- With **Union All**, the chosen pieces of every mesh go into the one you
  picked first.
- The mesh that cuts always cuts whole.

### Overlapping pieces

A driver may hold pieces that overlap: they cut as one solid. **Union** and
**Add** need an active mesh without overlapping pieces, so use **Union All**
on it first.

**Subtract** and **Intersect** can cut separate closed islands in the active mesh even when those islands overlap or touch. Each island stays independent through the cut.

A polygon that isn't flat is cut into flat pieces, one for each way it faces, so the result keeps the shape and can be cut again. A flat polygon stays one polygon for each piece.

## Subdivision and Catmull-Clark meshes

- A smoothed active mesh stays smoothed, in the command and in the Boolean step of a [Mesh Stack](../panels/mesh-stack-tool-steps.md). What comes from a plain driver, such as the cut walls, joins in with a hard edge all round each polygon, so it stays flat and meets the smooth surface without a gap.
- The cut works on the mesh's own points, not on the smooth shape you see. To cut the smooth shape, [Freeze](freeze.md) the mesh first.
- A plain active mesh cut by a smoothed driver stays plain with the command. The step makes it smoothed, with hard edges.
- With **Union All** every polygon keeps its type, and the step's **Driver Surface** is optional: the step joins the mesh's own pieces, and the driver too when there is one.

## Texture coordinates

The mesh's own polygons keep their UVs, and a hole's corners get the UVs that belong to their place. The walls of a cut carry the driver's UVs when it has a map of the same name. If it has none, the walls of a hole that goes right through take the UVs of its two rims, so they stretch across the map: give the driver UVs, or map the walls again afterwards.

## Related

- [Edit tab](index.md)
