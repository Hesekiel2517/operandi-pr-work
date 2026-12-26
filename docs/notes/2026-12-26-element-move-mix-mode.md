## What's new

- **Element Move** works with the **Falloff** menu: a falloff added on top
  combines with **Range** by its **Mix Mode**.

## Build log

- Mix Mode (EMV-41/42, branch element-move-mix-mode, on top of
  element-move-position-handle): `ActiveFalloff::weights_over`,
  `tweak::mix_falloff`. The tool's own Mix Mode is kept but changes nothing,
  as in the reference. Topology Pen, Drag Snap and Drag Snap Rigid still
  refuse a falloff (`Editor::takes_falloff`). Tests: `emv42_*` in
  `element_handle_tests.rs`. Open: EMV-Q13, Q14. Not hand-checked.
