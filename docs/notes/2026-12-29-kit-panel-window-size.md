## What's new

- A kit's panel in its own window opens as high as its content instead of
  mostly empty. A size you gave it is kept.

## Build log

- Kit panel windows open at their content's height, at most 600 (#2872,
  branch kit-panel-window-size). `kits/kit_panel_window.rs`,
  `form/panel.rs` `height_at`; `palettes.json` keeps the fitted size so a
  size the user chose can be told apart. Tests:
  `a_kit_panels_window_opens_as_high_as_its_content`,
  `height_at_is_the_height_the_panel_draws`. A panel with pictures or its
  own drawing keeps at least the old height. Not hand-checked on macOS or
  Windows.
