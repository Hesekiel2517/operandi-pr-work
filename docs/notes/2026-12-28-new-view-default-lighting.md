## What's new

- **Quality view**: new views are lit by the built-in light and the
  environment only, so the light every new scene comes with no longer
  brightens your model. To see the lights you place, set **Lighting Source**
  to **Default Viewport** or **Scene + Environment**.

## Build log

- New views start on Default + Environment instead of Default Viewport (the
  maintainer, 2026-12-28; replaces the starting value from #2143).
  `view/advanced_view.rs` `STARTING_LIGHTING`. The built-in presets still
  leave lighting alone, and now also keep a ticked Show Scene Lighting.
  Saved looks keep the source they were saved with. Tests:
  `new_views_start_without_the_scene_lights`,
  `presets_keep_show_scene_lighting`. Not hand-checked.
