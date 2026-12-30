<!-- help-ids: Set Smoothing Group, poly.setSmooth, Smoothing Group Manager..., Smoothing Group Manager, Select by Smoothing Group, select.smgp, Expand Selection by Smoothing Group ; template: tool ; since: 0.1.0 -->
# Smoothing groups

Choose which polygons shade smoothly together. Where two neighbors share a
smoothing group they can look smooth; where they don't, you get a crisp
edge. The shape itself doesn't change.

A smoothing group is one letter or digit, and capitals count as different
letters. A polygon can be in several groups at once: **AB** means it is in
**A** and in **B**.

## How to use

1. Select polygons in Polygon mode, or none to use the whole mesh.
2. Choose **Geometry > Smoothing Group Manager...**.
3. Click a letter. The selected polygons join that group. Click it again to
   take them out.

A lit letter means every selected polygon is in the group. A letter with only
its outline lit means some of them are; click it to add the rest.

To type a group instead, choose **Geometry > Polygon > Set Smoothing
Group...** or click **Set Explicit...** in the manager. What you type
replaces the group the polygons had. Leave the field empty to remove it.

With points or edges selected, nothing changes: smoothing groups go on
polygons.

## Select by group

In the manager:

| Do this | To |
|---|---|
| **Option/Alt**+click a letter | Select its polygons |
| **Shift**+click a letter | Add them to the selection |
| **Ctrl**+click a letter | Take them out of the selection |
| **Select Explicit...** | Type the group to look for |
| **Expand Selection by Smoothing Group** | Grow the selection over neighbors that share a group |

**Select Explicit...** finds every polygon that shares at least one letter
with what you type, so **AB** also finds polygons that are only in **A**. Turn
on **Exact Match Only** to find just **AB**. Leave the text empty to find the
polygons without a group.

You can also click polygons in the view. Choose **Select > Polygon Tag Type >
Smoothing Group** and press **4**. A click then selects every polygon with
exactly the same group: one in **AB** picks the other **AB** polygons, not the
ones only in **A**. A click on a polygon without a group clears the selection.

## How groups shade

A material's **Smoothing Groups** setting decides what the groups do:

| Setting | What you see |
|---|---|
| **Off** | Groups do nothing; only the smoothing angle counts. |
| **Crease** | Neighbors without a shared group get a crisp edge. Neighbors that share one still follow the smoothing angle. |
| **Force** | The same crisp edges, and neighbors that share a group are always smooth, even past the smoothing angle. |

A polygon in a group next to one without a group also gets a crisp edge. Two
polygons without a group simply follow the smoothing angle.

## Related

- [Split, Split Normals and Vertex Normal Tools](../edge/split.md): hard edges, another way to get crisp edges
- [Set Part and Set Material](part-material.md)
- [Polygon tab](index.md)
