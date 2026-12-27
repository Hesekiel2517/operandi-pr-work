## What's new

- On a **Mesh Stack's graph**, select several nodes and wires with a box or a lasso, or **Shift**/**Cmd**-click; drag them together, cut wires with **X**, or **Delete** them all, each as one undo step.
- On a **tool preset's graph**, select several nodes with a box or a lasso, or **Shift**/**Cmd**-click; drag them together, or **Delete** several layers at once, each as one undo step.

## Build log

- The Schematic gets a shared level layer, `nodes/schematic_level.rs` (`LevelShell`: canvas state, view, selection, pointer, Fit All / Fit Selected, zoom, the toolbar's Fit and Select groups, click / box / lasso selection and the cut switch), node graph plan 3.6 steps 1 and 2 (#2548). Tool presets use it; the rig's Select group draws through it (branch ng-level-shell).
- Step 3 (2026-12-27), on top of the canvas rules (#2650): the Mesh Stack level uses `LevelShell` too (NG-462a), which now also keeps the picked elbow and the modifiers, and draws each node's value cells. Several nodes are placed by one `operandi.graph.place` line. An unfolded stack on a rig page still selects one node at a time, through the rig's canvas. Materials and the rig's own selection follow.
