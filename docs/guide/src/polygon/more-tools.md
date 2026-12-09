<!-- help-ids: Chamfer Edit, Poly Haul, Sketch Extrude ; template: tool ; since: 0.1.0 -->
# Chamfer Edit, Poly Haul and Sketch Extrude

Three more interactive polygon tools.

## The tools

| Tool | Key | What it does |
|---|---|---|
| **Chamfer Edit** |  | Edits an existing chamfer or bevel: its width and rounding. |
| **Poly Haul** |  | Drag a polygon to pull it out and stretch its neighbours with it. |
| **Sketch Extrude** | **Alt+B** | Draw a stroke in the view; the selected polygons extrude along it. |

## Related

- [Polygon tab](index.md)
- [Selection modes](../selection/selection-modes.md)


## Haul again from the current result

With **Poly Haul** active, **Shift**-click in the viewport to keep the
current result as its own undo step. Drag again to haul from that result.
In **Extrude** mode, the next drag extrudes the caps from the previous haul.
