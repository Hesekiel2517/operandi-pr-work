## What's new

- A kit's views, such as a renderer's picture or its compositor, open in
  the **Left**, **Right** and **Lower Viewport**: click the view's name
  after the icons along the zone's top, or pick it from the **▾** list.
- Choosing something else with the arrow at the top right of a 3D or UV
  view in a viewport zone keeps the zone.
- **All Panels > Utilities** in a zone's list has the kit views too.
- **Split Quad** works on a kit's view and on an empty panel.
- The viewport zones also open when the only view shows a kit's view or is
  empty, and the icons along its top stay.
- After **Split Horizontal**, the viewport zones open beside the views
  again, not at the window's edge outside the toolbox.
- The name at the right end of a zone's icons is easy to read.

## Build log

- Kit views are zone contents (`Content::KitView`, branch
  kit-views-in-zones; WIN-PIE-Q3). `window_layout/zone_kit_views.rs`; the
  zone's pane is the same `Kit View <kit>.<view>` slot as in the view
  area. `operandi.panel.kind` on a zone's view goes through
  `operandi.layout.zone`.
- Tests: `zone_kit_views_tests.rs`.
- Provisional: the strip shows the views' labels, since a `[[view]]` has no
  icon.
