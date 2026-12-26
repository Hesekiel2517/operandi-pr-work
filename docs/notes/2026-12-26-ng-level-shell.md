## What's new

- On a **tool preset's graph**, select several nodes with a box or a lasso, or **Shift**/**Cmd**-click; drag them together, or **Delete** several layers at once, each as one undo step.

## Build log

- The Schematic gets a shared level layer, `nodes/schematic_level.rs` (`LevelShell`: canvas state, view, selection, pointer, Fit All / Fit Selected, zoom, the toolbar's Fit and Select groups, click / box / lasso selection and the cut switch), node graph plan 3.6 steps 1 and 2 (#2548). Tool presets use it; the rig's Select group draws through it. The Mesh Stack, materials and the rig's selection follow (branch ng-level-shell).
