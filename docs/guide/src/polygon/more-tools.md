<!-- help-ids: Chamfer Edit, Poly Haul, Sketch Extrude ; template: tool ; since: 0.1.0 -->
# Chamfer Edit, Poly Haul and Sketch Extrude

Three more interactive polygon tools.

## The tools

| Tool | Key | What it does |
|---|---|---|
| **Chamfer Edit** |  | Edits an existing chamfer or bevel: its width and rounding. |
| **Poly Haul** |  | Drag a polygon to pull it out and stretch its neighbours with it. |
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


## Haul again from the current result

With **Poly Haul** active, release the mouse and drag again to haul from
the current result. Each new haul keeps the previous edit as its own undo
step. You can also **Shift**-click to keep the current result.
In **Extrude** mode, the next drag extrudes the caps from the previous haul.
