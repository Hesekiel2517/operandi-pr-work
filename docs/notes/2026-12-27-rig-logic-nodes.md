## What's new

- **Schematic:** five new Value nodes: **Logic** (compare two values),
  **Math Multi** (Math with as many inputs as you like), **Measure
  Distance**, **Random** and **Intersect** (where a ray meets a mesh).
- Modifiers feed each other directly, one can drive several channels, and
  an input you don't wire has a value you can set in Properties.
- An item's **Visible** driven by a link or modifier now shows and hides it
  in renders and exports too, not only in the 3D views.

## Build log

- Chained rig modifiers: `<piece id>:out` names a modifier's output
  wherever a channel is read (`rig::OUT`, `rig_eval::outputs`); evaluation
  runs in dependency order and refuses loops. New kinds are
  `value_nodes.rs` entries without a MaterialX node, so materials don't
  offer them. Saved scenes: `node_chains.feature`.
- Driven Visible turns the evaluated copy's eye (`follow_driven_visible`),
  which renders, exports and picking read; the document's eye stays.
- Intersect (`rig_intersect.rs`) has several outputs
  (`ValueNode::more_outputs`, each a channel of its piece) and takes its
  mesh as `Mesh=<item>:world`. The mesh's search tree is kept by content
  stamp, so moving the item or the ray doesn't rebuild it.
- Tests: `rig_logic.rs`, `rig_intersect.rs`, `value_nodes.rs`. Open:
  RLN-Q01 to RLN-Q06.
