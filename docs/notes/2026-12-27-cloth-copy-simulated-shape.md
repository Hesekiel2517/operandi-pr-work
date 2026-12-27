## What's new

- **Copy** from a simulated cloth takes it as it is shown at the current frame, so a draped cloth can be pasted into an empty mesh item. Before, the paste jumped back to the cloth's starting shape.
- **Duplicate and Freeze** on the Cloth tab (and **Animate > Dynamics > Cloth > Duplicate and Freeze Cloth**) makes a new mesh item with the simulated shape and leaves the cloth simulating.

## Build log

- Copy from a cloth simulation (#2645). `physics/physics_cloth_copy.rs` `shown_cloth` gives the cloth's shown points and the torn or burnt polygons; `commands/clipboard.rs` `clipboard_source` copies from it (Cut too). `operandi.physics.cloth.freeze duplicate:true` (`physics_cloth_commands.rs` `physics_duplicate_frozen`). Tests: `tests/physics_cloth_copy.rs`. GUI pass: PHYSICS_GUI_QA.md step 33. Not hand-checked in the app.
