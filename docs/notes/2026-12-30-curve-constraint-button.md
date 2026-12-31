## What's new

- **Curve Constraint**, in the Deformers tab: pull a mesh toward a curve. The step can now fade out with distance, push away instead of pull, and use every curve of a mesh.

## Build log

- Curve Constraint (Jason, 2026-12-30: "lets get those going"), from
  SPLINE-BEZIER.md (SPB-60..67) and DEFORMERS.md (DFT-10, DFT-13, DFT-17). The
  existing step in core's `meshops/meshop_curve_constraint.rs` gets Falloff
  Threshold, Invert and Use All Curves, and measures in the world; its Radius is
  now called Threshold. `deform.crvConst.create` has the reference's name and
  argument.
- A step from an older scene keeps its result: no falloff, measured in the mesh's
  own space. New saved data: `scene-features/curve_constraint_falloff.feature`.
- Ours: no effector item, because it would do nothing (SPB-66); no editable
  gradients; Threshold 0 pulls every point, as before; the curve's own points stay.
- Open: `docs/questions/deformers-tab.md` (DFT-Q9).
- Tests: `tests/curve_deformer_items.rs` (the measured numbers),
  `deformers_tab_tests.rs`.
