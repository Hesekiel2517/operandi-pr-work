<!-- help-ids: Straight Skeleton..., poly.skeleton ; template: tool ; since: 0.1.0 -->
# Straight Skeleton

Build new polygons from the straight skeleton of a flat outline: the lines its corners trace when every edge moves inward at the same speed. Use it for hip roofs, clean insets of awkward outlines, or evenly spaced offset rings.

## How to use

1. Select polygons in Polygons mode, or none to use every polygon. Polygons that share edges form one piece; the piece's outer border and its holes are the outline.
2. Choose Geometry > Polygon > **Straight Skeleton...**.
3. Pick a **Mode**, set its values, and click **OK**.

The new polygons end up selected. The whole edit is one undo step.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | **Skeleton**: the piece becomes one flat polygon per outline edge. **Roof**: the same polygons raised into a hip roof. **Inset**: the outline moved inward by Offset, the band between made of skeleton polygons so it never overlaps itself. **Offset Copy**: new polygons from the outline moved inward; the piece itself stays. | Skeleton |
| **Maximum Height** | Roof: cut the roof off flat at this height. 0 makes the full roof. | 0 m |
| **Scale** | Roof: how high a point goes per unit of distance from the outline. 100% gives 45° slopes; negative values go down. | 100% |
| **Offset** | Inset and Offset Copy: how far inward. | 0.1 m |
| **Shift** | Inset and Offset Copy: how far the result moves along the piece's normal. | 0 m |
| **Steps** | Offset Copy: how many copies, evenly spaced up to Offset (and up to Shift). | 1 |

## Tips

- Each piece is flattened onto its own plane, at the average height of its outline, so a piece should be roughly flat. A piece facing any direction works.
- Points on the outline never move, so the result stays joined to the polygons around it.
- An outline that narrows can split into several islands when inset or offset; each island gets its own polygon.
- A flat top that would contain a hole is made of several polygons instead, because no polygon keeps a hole.
- A closed piece (a whole closed mesh) has no outline and is refused; select an open part of it.
- New points get UVs blended from the polygon they were made from; check seams after a big Roof or Inset.

## Related

- [Smart Inset](smart-inset.md)
- [Scale Offset, Flatten and Split](scale-offset.md)
- [Polygon tab](index.md)
