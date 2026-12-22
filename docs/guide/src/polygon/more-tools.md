<!-- help-ids: Chamfer Edit, Poly Haul, Sketch Extrude ; template: tool ; since: 0.1.0 -->
# Chamfer Edit, Poly Haul and Sketch Extrude

Three more interactive polygon tools.

## The tools

| Tool | Key | What it does |
|---|---|---|
| **Chamfer Edit** |  | Edits an existing chamfer or bevel: its width and rounding. |
| **Poly Haul** |  | Pull, bevel, scale, split, remove, tear or slide whatever is under the pointer. |
| **Sketch Extrude** | **Alt+B** | Draw a stroke in the view; the selected polygons extrude along it. |

## Using Chamfer Edit

1. Select the polygons of a chamfer or bevel strip (or the two polygons on
   either side of it), in Polygon mode.
2. Pick **Chamfer Edit**. It works under any Action Center setting.
3. Drag anywhere in the viewport: **right** widens the chamfer, **left**
   narrows it. A drag with the right mouse button changes **Segments**,
   and with the middle button **Depth** (how round it is).
4. Or type **Offset**, **Segments** and **Depth** in the tool's panel.

Narrowing stops before the chamfer would close up; the status line says
so. Chamfer Edit doesn't work with a falloff turned on.

## Related

- [Polygon tab](index.md)
- [Selection modes](../selection/selection-modes.md)


## Using Poly Haul

Pick **Poly Haul**, choose a **Mode**, and drag on the mesh. Nothing
needs to be selected: only the point, edge or polygon under the pointer
changes, in any selection mode.

| Mode | Works on | Drag |
|---|---|---|
| **Offset** | a polygon | Up or down moves it. Sides that meet their neighbour squarely stretch; the others get new walls. |
| **Extrude** | a polygon | Up or down moves it, with new walls on every side each time. |
| **Bevel** | a polygon, edge or point | Right insets a polygon; up bevels an edge or point. |
| **Scale** | a polygon or edge | Left or right. |
| **Split** | an edge | Start on the edge; the polygon is cut across from there. |
| **Remove** | a polygon, edge or point | Click it. Removing an edge or point joins the polygons round it. |
| **Tear** | an edge or point | Pulls it loose from its neighbours. |
| **Slide** | an edge or point | Moves it along the edges beside it. |

A drag that starts off the mesh in **Offset**, **Extrude** or **Scale**
hauls the selected polygons instead.

## Haul again from the current result

With **Poly Haul** active, release the mouse and drag again to haul from
the current result. Each new haul keeps the previous edit as its own undo
step. You can also **Shift**-click to keep the current result.
In **Extrude** mode, dragging the same polygon again adds another step;
in **Offset** mode it just moves further.
