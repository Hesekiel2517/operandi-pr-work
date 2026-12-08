<!-- help-ids: Move, Rotate, Scale, Transform, xfrm.move, xfrm.rotate, xfrm.scale, xfrm.transform, Toggle UV Tear Off ; template: tool ; since: 0.1.0 -->
# Move, Rotate, Scale and Transform

**Move**, **Rotate** and **Scale** move, turn or resize the selection about the action centre; **Transform** does all three at once.

## How to use

1. Select the points, edges or polygons to change (or items, in Items mode).
2. Click **Move**, **Rotate**, **Scale** or **Transform**.
3. Drag a handle in the view, or type values in **Tool Properties**.
4. Press **Q**, or click **Drop Tool**, to keep the change. **Cancel** takes it back.

**Scale**'s centre handle (the large circle in a 3D view, the centre square in a UV view) resizes evenly: drag right or up to enlarge, left or down to shrink.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Translate**, **Rotate**, **Scale** | **Transform** only: which parts the tool uses. While one is off its X, Y and Z rows are grey ("Turn on Translate first"), its handles leave the view (Translate: the arrows and plane circles; Rotate: the rings; Scale: the scale boxes) and its fields take no values; turning it off puts its values back to no change. With **Translate** off the centre shows as a pale dot, and dragging there or away from the handles still moves the selection. | On |
| **Position**, **Rotation**, **Scale Factor** | How far to move, turn or resize along X, Y and Z. | 0 m, 0°, 1 |
| **Negative Scale** | **Scale** and **Transform**. Off, a scale stops at 0 %: typing −100 % flattens the selection onto the centre and the field reads 0 %. On, it mirrors the points (or the item); mirrored polygons then face the other way. | Off |
| **Slip UVs** | Moved points take the UVs the surface had where they land, so the texture stays where it was while the mesh slides under it. Only movement along the surface counts, and past the edge of the mesh the last polygon's UVs carry on. Every UV map slips. Not in Items mode. | Off |

Some rows show their value in grey until they are measured: **Morph**, **Pivot**, **Position Only** and **Compensation** (items only), **Absolute Handle**, **Absolute Size**, **Haul** and **Transform Normal Maps**.

## Separate UVs while transforming

Select the UV polygons you want to move away from their neighbours. In
the UV view, turn on **Tear Off** in **Tool Properties**, then drag a
handle. The polygons come away at their shared UV edges. If you select
points or edges, the polygons using them come away.

**Tear Off** starts off and keeps its value when you switch UV transform
tools. With the pointer over the UV view, press Shift+D to toggle it.
For one drag with Move, Rotate, Scale or Transform, hold Ctrl+Shift
(Cmd+Shift on a Mac) as you start the drag. The checkbox keeps its value.

Use **UV Symmetry** to mirror the UV edit across a U or V line. Both
controls appear in UV views. To stretch the piece along one axis, use
**Scale U** or **Scale V**. With Bend, drag horizontally to change the
angle. The scene file saves the edited UVs. **Tear Off** is a session setting.

## Related

- [Action centers](../interface/action-centers.md): where the tools turn and resize about
- [Element Move](element-move.md)
