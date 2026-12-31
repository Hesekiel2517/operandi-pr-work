## What's new

- The **Game** tool set has an **Angle** field under **Harden**, so you can set how sharp an edge must be for **Harden by Angle** without opening **Vertex Normal Tools**.

## Build log

- The field is the palette's own Angle option (VN-6: 40°, 0 to 180°), as the form widget `normals.hardenAngle` (branch game-harden-angle). `items/vertex_normal_ui.rs` `harden_angle_field`.
- A new angle no longer runs Recalculate: it changes no normals, and dragging the field would have added an undo step per frame. Tests: `the_game_set_angle_row_drives_harden_by_angle`, `a_new_angle_adds_no_undo_step`. Not hand-checked.
