## What's new

- **Schematic**: click a modifier or constraint node to see and change its settings in **Properties**.
- **Schematic**: an expanded modifier node shows the value of its free inputs, and you can drag or type them on the node.

## Build log

- NG-95, NG-221, NG-261 for rig nodes (branch ng-rig-node-values).
  `rigging/rig_node_props.rs` (the Node tab), `rigging/value_cells.rs`,
  `rig::input_setting`, `rig_schematic::value_w`. A rig node's channels now
  have units wherever they show (`channel_row::piece_kind`): offsets in
  metres, degrees and percent, on/off channels as checkboxes.
  Tests: `rig_node_props_tests.rs`. Not hand-checked.
- Not built: the channel dropdown of NG-221a, and an own value for Math's A
  and B, which read 0 while unwired.
