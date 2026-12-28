## What's new

- **Camera view follows a camera its rig moves.** With a camera on a link,
  a constraint or another modifier, the view stayed where the camera was
  without them, while renders were right. The lens follows too, and so does
  Light view. Navigating in the view of such a camera says that its rig
  places it instead of moving it unseen.

## Build log

- `sync_camera_view` read the document scene; it reads `Editor::posed` now
  (`camera_light_ui.rs` `posed_camera`). Navigating asks
  `rig::driven_by` before it writes the item. Tests: `camera_view_settle_tests.rs`.
