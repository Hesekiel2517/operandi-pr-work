## Build log

- The Schematic gets a shared level layer, `nodes/schematic_level.rs` (`LevelShell`: canvas state, view, selection, pointer, Fit All / Fit Selected, zoom, the toolbar's Fit group), first step of node graph plan 3.6 (#2548). Tool presets use it; nothing changes for the user. The Mesh Stack, materials and the rig follow (branch ng-level-shell).
