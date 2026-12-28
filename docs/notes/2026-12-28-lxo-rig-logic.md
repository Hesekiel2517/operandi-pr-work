## What's new

- **LXO scenes bring in their switches and logic.** Logic, Switch, Math
  Multi and Random nodes come in with Math and Expression, wired to each
  other as they were. Options that show and hide parts of a scene work, and
  so does a switch between cameras.

## Build log

- LXA-74 (branch rig-logic-import). `lxo/rig_import_modifiers.rs` starts at
  the channels that end a chain and makes a piece the first time something
  asks for it, so nodes nothing reads stay out and are counted. A switch of
  channel bundles becomes one Switch per channel. Inputs of a node that takes
  a list keep the file's order (the second number of a channel link). Tests:
  `lxo_rig_logic`, on files the test writes itself. Open:
  `docs/questions/lxo-rig-logic.md`. Not built: matrix nodes, arrays,
  distances whose items the file doesn't link.
