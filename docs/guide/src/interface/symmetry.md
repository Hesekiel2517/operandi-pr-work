<!-- help-ids: Toggle Symmetry, Symmetrize Positive, Symmetrize Negative, Symmetrize Polygons Positive, Symmetrize Polygons Negative, Symmetry Tool ; template: concept ; since: 0.1.0 -->
# Symmetry

With Symmetry on, what you do on one side of a mesh also happens on the other. It
works on points, edges and polygons, not on whole items.

## Turn it on

1. Click **Symmetry** in the [Mode bar](window.md). It mirrors across **X**, or
   across the axis you used last.
2. Select something on one side. Its twin is selected too.
3. Use any tool. Both sides change.

An outline in the view shows where the mirror is. Click **Symmetry** again to turn it
off.

## Change the mirror

Right-click **Symmetry**.

| Setting | What it does |
| --- | --- |
| **Axis** | The direction to mirror along. **Arbitrary** lets you type one. |
| **Offset** | Moves the mirror along that direction. |
| **Work Plane** | Mirrors across the [work plane](work-plane.md) instead of the mesh's own middle. |
| **Topology** | Finds twins by how the mesh is connected, so sides that don't quite match still work. |
| **Join at Center** | Points you drag stop at the mirror, and pairs that meet there become one point. Off to start with. |
| **Show Asymmetries** | Marks points that have no twin with small yellow squares. |

## Join the two halves

1. Turn on **Join at Center**.
2. Drag a border toward the mirror with **Move**, **Rotate**, **Scale**,
   **Transform** or **Element Move**. The points stop at the mirror.
3. Let go. Each pair that met there is now one point. One undo takes it all back.

To get a point loose again, drag it back before you let go.

- A pair joins only if both points started away from the mirror. Points that already sat
  on it are left alone.
- If joining would break the mesh, no pair joins and the status bar says so. This happens
  when you push two rows of points flat against the mirror, or two closed boxes face to
  face. Undo, and drag only the border.
- A [morph](../panels/vertex-maps.md) can't join points, so there they only stop.
- **Extrude**, **Edge Extend**, **Edge Slide**, **Vertex Slide** and **Bend** don't join
  yet. The status bar tells you.

## Fix a mesh that isn't symmetrical

Turn Symmetry on, right-click the button and open **Commands**.

| Command | What it does |
| --- | --- |
| **Symmetrize Positive** | Moves the points on the minus side to match the plus side |
| **Symmetrize Negative** | The same, the other way |
| **Symmetrize Polygons Positive** | Deletes the minus half and rebuilds it from the plus half |
| **Symmetrize Polygons Negative** | The same, the other way |
| **Symmetry Tool** | Drag to snap points that nearly match |
| [**Select Symmetrical**](../selection/select-tab.md) | Selects the twin of what you selected |

## Where the mirror plane is

New shapes always mirror across the work plane. Edits mirror across the mesh's own
middle, unless **Work Plane** is on. If you draw a pair on a tilted work plane, keep
**Work Plane** on to edit both halves.

## With a falloff

Set the [falloff](falloffs.md) up on the plus side. The other side gets its mirror
image.

## Related

- [Symmetrize](../duplicate/symmetrize.md)
- [Mirror](../duplicate/mirror.md)
- [Action Centers](action-centers.md)
