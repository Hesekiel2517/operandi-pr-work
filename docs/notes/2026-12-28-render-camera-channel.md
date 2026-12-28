## What's new

- **Render Camera** is a channel: key it to cut between cameras, and store a
  different camera in each action and render pass. Playblasts through
  **Render Camera** follow the cuts.

## Build log

- `renderCamera` on the Render item (layer 0), a camera item's id, always
  stepped. `render/render_camera_channel.rs`. Order: entered shot, active
  pass, keys or action, Set as Render Camera. A shot's camera now sits
  beside the channel (`shots::Active::camera`), so a shot never edits keys
  or passes. Tests: `render_camera_channel` in core and app. Not
  hand-checked. Not built: a pass's or keyed `cameraIndex` from LXO (RP-Q14).
