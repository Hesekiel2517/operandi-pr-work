<!-- help-ids: Curve Extrude, Bezier Extrude, B-Spline Extrude, Pen Extrude, Curve Clone, Curve Instance, Curve Instancer, Curve Transform, Bezier Clone, Bezier Instance, Bezier Instancer, Bezier Transform, B-Spline Clone, B-Spline Instance, B-Spline Instancer, B-Spline Transform, Pen Clone, Pen Instance, Pen Instancer, Transform Pen ; template: tool ; since: 0.1.0 -->
# Path tools

The path tools work along a path you click out in the view: a smooth **Curve**, a **Bezier** path with handles, a **B-Spline**, or a straight-line **Pen** path. **Extrude** stretches the selected polygons along the path; **Clone** puts copies along it.

![Copies of a 1 m cube along a curve clicked out with Curve Clone](../images/path-clone.png)

## How to use

1. Select the polygons to extrude or copy.
2. Click the tool on the **Duplicate** tool tab: **Curve Extrude** (Control-click:
   **Bezier Extrude**) or **Curve Clone**, or one of the other path buttons.
3. Click in the view to place the path's points, as with the
   [Curve](../modeling/curve.md), [Bezier](../modeling/bezier.md),
   [B-Spline](../modeling/b-spline.md) and [Pen](../modeling/pen.md) tools.
4. Press **Q**, or click **Drop Tool**, to keep the result.

## Follow a curve you already have

Already drew the curve? Use it as the path instead of clicking a new one.

1. In Polygons mode, click the curve, then Shift-click the polygons to extrude.
2. Click **Curve Extrude** (or Bezier or B-Spline Extrude). The selected curve becomes the path.
3. Press **Q**, or click **Drop Tool**, to keep the result.

The curve can also sit in another mesh, and this works for the Clone buttons too: start the tool, then pick the curve from **Follow Curve** in the path section of the tool's properties. The list shows every curve in the scene, by item name.

Either way the curve's points are copied into the path, so the tool switches to the curve's own kind (a straight-line curve becomes a Pen path). The original curve is left alone. You can still drag the copied points in the view; the path is then your own, and **Follow Curve** goes back to **None (draw in the view)**.

Where the result goes depends on **Start at Source**. On (the default for Curve, Bezier and B-Spline Extrude), the curve's shape starts at your polygons, wherever the curve itself sits. Off, the sweep runs along the curve where it is.

To keep the result tied to the curve, so that it follows when you reshape the curve later, use the **Curve Extrude** step in the Mesh Stack instead, with the curve's mesh as its **Path Item** (see [Tool steps in the Mesh Stack](../panels/mesh-stack-tool-steps.md)).

## The tools

| Path | Extrude | Clone | Instance | Instancer | Transform |
|---|---|---|---|---|---|
| Curve | Curve Extrude | Curve Clone | Curve Instance | Curve Instancer | Curve Transform |
| Bezier | Bezier Extrude | Bezier Clone | Bezier Instance | Bezier Instancer | Bezier Transform |
| B-Spline | B-Spline Extrude | B-Spline Clone | B-Spline Instance | B-Spline Instancer | B-Spline Transform |
| Pen | Pen Extrude (one section per point) | Pen Clone (one copy per point, turned to follow the path) | Pen Instance | Pen Instancer | Transform Pen |

**Alt**-click **Curve Clone** for **Curve Instance**.

## Related

- [Duplicate tab](index.md): copies, instances, Instancers and Transform versions
- [Clone](clone.md)
