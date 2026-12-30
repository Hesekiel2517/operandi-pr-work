## What's new

- **Mesh Stack operations** change as you drag. Pick or add one, then drag in
  the view with the left, middle or right button to change its numbers. No
  tool to turn on. Press **Q** to go back to selecting.

## Build log

- #2914, MSH-01..26 (branch claude/mesh-stack-drags): `[[meshop]]` rows for 52
  operations in `presets/factory-hauls.toml`; one direction can now drive
  several values (`haul::Pair` holds lists). App side in
  `items/mesh_op_drag.rs`; a deformer's drags change its effector. Tests:
  `haul_meshop_tests`, `every_meshop_row_names_an_op_and_numbers_on_its_form`.
  Not hand-checked. Open: MSH-Q5..Q8.
