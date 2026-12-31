## What's new

- **Expression Multi** is a new Value node in the Schematic: up to four
  formulas that share their inputs, each with its own output. An input you
  don't wire has a value you can set or key.

## Build log

- `rigging/formula_node.rs` holds the formulas of Expression and Expression
  Multi: names, inputs, values, command arguments. A modifier can now have
  several own outputs (`rig::modifier_outputs`, `Rig::outputs`); Expression
  Multi drives channels only through links from them (`<piece>:outX`).
- The Edit Expression prompt moved from `schematic_ui.rs` to
  `rigging/formula_prompt.rs`, with one field per formula. Esc closes it.
- Saved scenes: `expression_multi.feature`.
- Tests: `expression_multi.rs`, `rig_ui_tests.rs`. Built on the chained
  value nodes (branch rig-logic-nodes) and expression-functions.
- Its expanded node has a value cell for each unwired input
  (`value_cells.rs`). Other rig nodes look as before.
