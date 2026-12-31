# World and Local buttons: open questions

The rules are WORLD-LOCAL.md (WLT-01..46). Items and component modes are built. Left as it was:

- **WLT-Q1 (answered) Component modes.** WLT-30..46, built. Ours where nothing
  was measured: squares, regular shapes, patches and points use the axes Local
  in the Action Center menu gives them alone (WLT-35, 37, 38); the handle shows
  the axes of the piece picked last (WLT-40); Local with several meshes has one
  center, as World (WLT-46); with a shifted pivot the center is the pivot, as in
  Items mode. The polygon tools' Scale and the UV tools keep what they did.
- **WLT-Q2 Neither button on, several items with turned parents.** WLT-21 moves
  each item along its own parent's axis when an arrow is dragged. Ours moves them
  together in the world (MAM-Q10, IRS-I1). What a free drag, not along an arrow,
  does to items whose parents point different ways is not measured; along their
  own parents' axes they would drift apart under the mouse.
- **WLT-Q3 A parent picked with its child, a fixed work plane.** Not measured.
  World follows a fixed work plane's axes, as Origin does. With a shifted pivot
  the handle sits on the pivot (WLT-17); Move and Scale there are not measured.
