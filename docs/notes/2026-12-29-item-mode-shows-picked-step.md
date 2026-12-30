## What's new

- **Mesh Stack:** picking a lower step in Items mode now shows the mesh at that step, as the other modes do, and **Ghosted** and **Hide** work there too (#2922).

## Build log

- #2922, from the bug fixer's batch 2026-12-29_1230 (PR #2950). Item mode follows the picked step for display, ghost and viewport picking (MSS-31, MSS-102, MSS-103 name no mode). Renders still use the full result. Test: `item_mode_shows_selected_mesh_op`. No hand check yet.
