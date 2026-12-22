<!-- help-ids: Smooth, xfrm.smooth ; template: tool ; since: 0.1.0 -->
# Smooth

**Smooth** evens out bumps: it pulls each point toward its neighbours, or lets the surface flow smooth along its curvature.

![A sphere smoothed with Strength 1 and Iterations 5](../images/smooth.png)

## How to use

1. Select what you want to change, or nothing to work on the whole mesh.
2. Click **Smooth** in the **Move Tools** section of the **Deform** tool tab, or press **Shift+S** in **Vertices**, **Edges** or **Polygons** mode.
3. Drag left or right in the view to change **Strength**, or type it.
4. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

Smoothing shrinks a closed shape a little each pass; **Preserve Volume**
holds it at its size.

## Average or Curvature Flow

**Method** chooses how a point moves:

- **Average** pulls each point toward the plain average of the points it shares an edge with. Long and short edges count the same, so a mesh with uneven polygons also slides sideways.
- **Curvature Flow** follows the surface's angles instead. Noise and small dents go first and the overall shape stays, and points don't slide along the surface. It solves each step in one go, so a high **Strength** such as 20 is still stable: raise **Strength** rather than **Iterations**. Points you didn't select hold the surface in place around the change. A closed piece that is selected as a whole keeps its size.

Curvature Flow works on polygons; lines and loose points stay put.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Method** | **Average** or **Curvature Flow** (see above). | Average |
| **Strength** | How far each pass moves the points, from 0 to 1 (Average). For Curvature Flow, how long the surface flows per pass; any value up to 100 is stable. | 1 |
| **Iterations** | How many passes to make. | 1 |
| **Lock Boundary** | Points on open borders stay put. | Off |
| **Lock Corner** | Border points used by only one polygon stay put. | On |
| **Preserve Volume** | Keeps the shape from shrinking. | Off |
| **Lock Sharp Edges** | Keeps edges sharper than **Sharp Angle** in place. | Off, 60° |
| **Slip UVs** | Moved points take the UVs the surface had where they land, so the texture stays put. Not in Item mode. | Off |

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Selection modes](../selection/selection-modes.md)
