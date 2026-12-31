## What's new

- **A live renderer's name no longer covers the work plane's.** In a 3D view
  drawn by Storm or another kit's renderer, its name now stands beside
  **XY · Automatic** in the lower-left corner instead of on top of it.

## Build log

- `renderer_name_origin` (`viewport/view_overlays.rs`) puts the name beside the
  plane widget while that shows, and in the corner when **Actual Plane Badge**
  is off. The widget's click area and the name share `plane_badge_rect`. Test:
  `a_drawing_renderers_name_stays_clear_of_the_plane_widget`.
