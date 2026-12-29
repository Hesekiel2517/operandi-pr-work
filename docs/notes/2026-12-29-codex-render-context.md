## What's new

- Renderer kits can show a picture as it refines in the Render window and skip those updates when rendering a frame range.

## Build log

- Pass `OPERANDI_RENDER_PREVIEWS` to renderer helpers in `kit_render.rs` and
  `render_ui.rs`. The listing test checks discovery and
  `only_interactive_renders_request_intermediate_pictures` checks the switch
  from F9 to a file render and back. Tested F9 and a two-frame range on macOS.
