<!-- help-ids: cable.grow, Cable Grow ; template: tool ; since: 0.1.2 -->
# Cable Grow

Cable Grow is a Mesh Stack operation that lets curves grow along themselves. Where curves touch they form a tree: the root grows first, and every branch starts the moment the root's front reaches it. At any **Growth** value the result is an exact piece of the drawn curves, as lines, so you can put [Cable Geometry](cable-geometry.md) on top to grow real cables.

## How to use

1. Draw the curves in a mesh item of their own. Let every branch start on the curve it grows out of (snap its first or last point onto that curve, or stay within **Attach Tolerance**).
2. Select the mesh and choose Add Operator > Curves > **Cable Grow** in the Mesh Stack.
3. Drag **Growth** from 0% to 100%.
4. To get cables, add **Cable Geometry** above it. The `cable_radius` weight map of your curves is carried onto the lines, so the cables keep their radius.

The drawn curves are replaced by the lines. Growth is a plain value for now; it can't be keyed yet.

## The tree

**Root Mode** decides where growth starts: at the curve with the **Lowest Point** along **Root Axis**, at the **Longest Curve**, or at the curves the operation's **Selection** picks. Curves that touch nothing grow as trees of their own. A stroke drawn straight across another curve is cut there into two branches that both grow away from the crossing.

**Timing** decides how long each piece takes: by its **Arc Length** (a long branch takes longer), **Normalized** (every piece takes the same time) or **Simultaneous** (everything grows at once, without waiting for its parent). **Branch Delay** makes every branch wait a share of its parent's time after the front has passed; **Delay Variation** adds a random share on top (from **Seed**).

## Properties

| Name | What it does | Default |
|---|---|---|
| **Growth** | How far the tree has grown. | 100% |
| **Trail** | Erases the lines behind the front, this far behind it. 0 keeps everything. | 0% |
| **Direction** | **From Root**: grows outwards. **To Root**: the tips start and growth runs back to the root. | From Root |
| **Easing** | **Linear**, **Smoothstep**, **Ease In** or **Ease Out** over the whole growth. | Linear |
| **Hierarchy** | Off: no tree, every curve grows on its own from its start. | On |
| **Root Mode** | Where growth starts (see above). With **Selection** and nothing picked, **Lowest Point** applies. | Lowest Point |
| **Root Axis** | The axis **Lowest Point** measures along, and which end of a root starts. | Y |
| **Attach Tolerance** | How close a curve's end must be to another curve to hang off it. | 10 mm |
| **Timing** | How long each piece takes (see above). | Arc Length |
| **Branch Delay** | Extra wait of every branch, as a share of its parent's time. | 0% |
| **Delay Variation** | A random extra wait per piece. | 0% |
| **Seed** | Another seed gives other random delays. | 0 |
| **Grow Mode** | **Stretch**: every line keeps its point count, the points slide along as it grows. **Fixed**: the points sit where they end up and the front runs through them (the point count changes). | Stretch |
| **Segments By** | **Count**: **Segments** per curve, shared out by length. **Length**: one segment every **Segment Length**. | Count |
| **Segments** | Segments of a whole curve. | 32 |
| **Segment Length** | Segment length with **Segments By** **Length**. | 20 mm |
| **Weight Maps** | Writes `CG_Thickness`, `CG_Age`, `CG_Order`, `CG_Tip` and `CG_RootDistance` onto the lines (0 to 1). | Off |
| **Pass Maps** | Carries the curves' weight and colour maps onto the lines. | On |
| **Min Tip** | No piece is ever shorter than this. A branch's stub rides on its parent's growing tip until the front gets there, so wires leave a growing sheath at their drawn angle. | 0 mm |

## Selecting the result

Later operations can pick the lines by Select by Previous Operation: **Root** (the roots), **Terminal** (pieces with no branches on them), and **Waiting**, **Growing** and **Done** by how far each piece has grown.

## Tips

- With **Grow Mode** **Stretch** the point and line counts never change while Growth moves, so caches and motion blur stay stable. A piece that hasn't started is a tiny line at its start, so its line never disappears.
- Set **Min Tip** to about a cable's diameter when Cable Geometry sits above, so a sheath's junction with its wires exists from the start.

## Related

- [Cable Geometry](cable-geometry.md)
- [Curve tab](index.md)
- [Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md)
