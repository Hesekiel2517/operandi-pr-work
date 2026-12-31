## What's new

- Renders and **Preview** look through a camera where its links, constraints
  and expressions put it, with its linked **Focal Length**, and lights shine
  from where theirs put them, with their linked **Intensity**. They used the
  values from before.

## Build log

- Final renders, kit renderers, Preview's camera and the headless render
  read the camera and lights from `Editor::posed`, as the meshes already
  were (#2952, branch render-driven-items). `render/render_ui.rs`,
  `render/preview_ui.rs`, `operandi-mcp` `render.rs`. Tests:
  `render_driven_tests.rs`, `a_linked_camera_and_light_render_where_the_rig_has_them`.
  Camera view in the 3D view is PR #2859's. Not hand-checked.
