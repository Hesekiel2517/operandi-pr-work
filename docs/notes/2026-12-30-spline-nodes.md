## What's new

- **Spline**, in the Deformers tab: a row of nodes with a curve through them. Drag a node and the mesh bends along the curve.

## Build log

- Spline (Jason, 2026-12-30, on a card: "Draggable points, like Modo"), from
  SPLINE-BEZIER.md (SPB-01..18) and DEFORMERS.md (DFT-12, DFT-18, DFT-19). Core
  `meshops/meshop_spline_nodes.rs`: the step Spline Nodes
  (`deform.splineNodes.item`), next to the older Spline Deformer, which follows a
  curve drawn in a mesh. The nodes are plain locators with a setup place, kept the
  way a joint's is. `deform.spline.create` has the reference's name and arguments.
- App: the Spline window in `items/deformers_tab.rs`, the curve in the view in
  `viewport/spline_nodes_view.rs`.
- New saved data: `scene-features/spline_nodes.feature`.
- Ours: the window starts with three nodes along the mesh's longest side instead
  of none (DFT-18); there is no effector item, because it would do nothing
  (SPB-03); no extra roll in the one case without a rule (SPB-18); between 0 and
  100 %, Elastic goes evenly; deleted nodes are skipped.
- Open: `docs/questions/deformers-tab.md` (DFT-Q1, DFT-Q7, DFT-Q8).
- Tests: `tests/spline_nodes.rs` (the measured tables among them),
  `deformers_tab_tests.rs`.
