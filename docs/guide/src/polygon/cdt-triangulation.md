<!-- help-ids: CDT Triangulation..., poly.cdt, poly.cdt.meshop.item ; template: tool ; since: 0.1.0 -->
# CDT Triangulation

Split polygons into well-shaped triangles, add points until no triangle is too thin, or cut a concave polygon into as few convex pieces as possible.

## How to use

1. Select polygons in Polygons mode, or none to use every polygon of the mesh.
2. Choose Geometry > Polygon > **CDT Triangulation...**.
3. Pick a **Type**, set its values, and click **OK**.

The new polygons end up selected. The whole edit is one undo step.

## Types

- **Constrained Delaunay**: triangles over the polygon's own corners, with no new points. Of all the ways to do that, it picks the one with the fewest thin slivers. A convex quad is split by the **Quad Rule** instead.
- **Conforming Delaunay**: adds points inside the polygon and on its edges until every triangle meets **Minimum Angle** and no edge is much longer than the edge size. A point put on an edge also goes into the polygon on the other side of it, so the mesh stays joined.
- **Convex Partitioning**: cuts each concave polygon into the fewest convex polygons it can, using only its own corners. Convex polygons stay as they are.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Type** | Constrained Delaunay, Conforming Delaunay or Convex Partitioning (see above). | Constrained Delaunay |
| **Quad Rule** | Constrained Delaunay: how a convex quad is split. **Split 1 to 3** and **Split 2 to 4** cut between those corners; **Shortest Diagonal** and **Longest Diagonal** pick by length. | Split 1 to 3 |
| **Maximum Edge Size** | Conforming Delaunay: **By Ratio** sets the edge size from each polygon's own size; **By Length** uses one length for all. | By Ratio |
| **Scale** | By Ratio: the edge size as a share of the square root of the polygon's area. 0% sets no size limit. | 50% |
| **Size** | By Length: the edge size. 0 sets no size limit. | 0.5 m |
| **Minimum Angle** | Conforming Delaunay: no new triangle gets a smaller angle, 1° to 30°. | 20.7° |

Rows the chosen Type doesn't use are greyed out.

## Tips

- Each polygon is worked in its best-fit plane, like **Triple**. New points sit on the polygon: on its edge, or on its surface inside.
- A polygon whose outline crosses or touches itself is left as it was; the status line names it.
- A diagonal is never put where the mesh already has an edge, since that edge would then belong to three polygons.
- New points get UVs, weights, morphs and colours blended from the corners around them.
- The edge size is kept roughly, through each triangle's area, so an edge can come out somewhat longer.
- Higher Minimum Angle and a smaller edge size both add many points. A size that would add more than 200,000 points is refused.
- The Mesh Stack has the same tool as the **CDT Triangulation** operator (Polygon group), for a procedural version.
- From a script: `poly.cdt type:conforming edge:length edgeSize:0.1 angle:25`. The command on its own opens the dialog.

## Related

- [Triangles and quads](triangles.md)
- [Straight Skeleton](straight-skeleton.md)
- [Polygon tab](index.md)
