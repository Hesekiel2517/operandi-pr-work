## What's new

- **Bezier**, in the Deformers tab: bend a mesh along a row of nodes and shape the curve by dragging their tangents.
- Spline and Bezier bends can also twist, scale and slide the mesh: **Use Twist**, **Use Scale** and **Slide** in the step's properties. Duplicate a node to add one.

## Build log

- Bezier and the rest of Spline's settings (Jason, 2026-12-30, on a card:
  "Draggable points, like Modo"), from SPLINE-BEZIER.md (SPB-20..51). The step
  Bezier Nodes (`deform.bezierNodes.item`) is the Spline Nodes step with a Bezier
  curve; both are in core's `meshops/meshop_spline_nodes.rs`. A node's tangents are
  user channels with a setup value (`meshops/node_tangents.rs`), so they key and
  save like any channel. `deform.bezier.create` has the reference's name and
  arguments.
- A duplicated node joins its curve right after the original (SPB-51). A mesh
  duplicated together with its nodes gets the copied nodes.
- App: one window for both in `items/deformers_tab.rs`; the tangents in the view in
  `viewport/spline_nodes_view.rs`, with no tool on.
- New saved data: `scene-features/bezier_nodes.feature`.
- Ours: with Break off, dragging either tangent moves both (SPB-43); past the end,
  Slide goes on meter for meter (SPB-25); no Mirror and no Orbit Twist (SPB-28,
  SPB-29); Use Scale on a curve along Y or Z uses the two sizes across it (SPB-30).
- Open: `docs/questions/deformers-tab.md` (DFT-Q7, DFT-Q8).
- Tests: `tests/spline_nodes.rs` (the measured tables), `deformers_tab_tests.rs`.
