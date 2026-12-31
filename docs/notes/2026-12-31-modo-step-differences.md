## What's new

- **Edge Bevel** steps in the Mesh Stack have **Mitering Offset**, like the
  tool, and imported ones use it.
- **Bridge** in **Curve** mode no longer bulges the sides that should run
  straight when the two ends are twisted.
- **Convert UV to Mesh** steps keep the mesh and add the flat copy beside it.
  Steps in older scenes still give the flat copy alone; **Keep Mesh** switches.

## Build log

- Mesh Stack steps that differed from the measured results
  (LXO-MESH-OPERATIONS part 4, branch modo-step-differences). Edge Bevel
  passes its mitering on as support (`mesh_stack_tools.rs`); Bridge's Curve
  column with a zero end tangent runs straight (`edges/bridge.rs`, tool and
  step); Edge Slide with a UV map name leaves the points (LMO-121); Convert UV
  to Mesh has `keepMesh` (`uv_to_mesh_keeps_mesh.feature`, answers MOQ-55).
  Tests: `tests/mesh_step_measured.rs`. Open, being measured: Edge Slide round
  corners and its UVs (docs/questions/edge-slide.md), other zero tangents
  (docs/questions/bridge-step.md), Freeze's points on a curve. Not checked by
  hand.
