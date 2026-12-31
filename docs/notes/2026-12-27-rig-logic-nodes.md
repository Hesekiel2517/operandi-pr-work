## What's new

- **Schematic:** four new Value nodes: **Logic** (compare two values),
  **Math Multi** (Math with as many inputs as you like), **Measure
  Distance** and **Random**.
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
- A modifier that gives no value (off, on a loop, dividing by zero) leaves
  every target at its own value, the first and the linked ones alike
  (`rig_eval::wired_value`).
- Points have an input per part, named like an item's (`A.X`), so a whole
  `pos` can take one wire later. `operandi.graph.query` leaves out the
  input a Switch or Math Multi offers for one more (`is_offer`, NG-26).
- Driven Visible turns the evaluated copy's eye (`follow_driven_visible`),
  which renders, exports and picking read; the document's eye stays. Only
  the driven value counts, Default included (RLN-Q03).
- Switch cuts off a fraction of Index and gives 0 below the first choice; it
  rounded, and picked the first, before.
- Tests: `rig_logic.rs`, `value_nodes.rs`. RLN-Q01, Q03 and Q04 are
  answered; Q02 is provisional for the inputs of other modifiers.
