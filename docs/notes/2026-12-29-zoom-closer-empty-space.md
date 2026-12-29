## What's new

- **Zooming in** over empty space no longer stops 3 cm from the middle of
  the view. It goes on to a hundredth of a millimetre, in every 3D view.

## Build log

- Zoom limit about the orbit centre 3 cm -> 0.01 mm (#2889, branch
  zoom-closer-empty-space). `view/camera.rs` `MIN_DISTANCE`; the near clip
  follows the distance below 3 cm; box zoom, the 3D mouse and the render
  preview share the limit; `grid.wgsl` axis lines keep their width close up.
  Tests: `every_zoom_over_empty_space_passes_3_cm`,
  `zooming_about_the_centre_passes_3_cm_and_keeps_it_drawn`,
  `the_grid_looks_the_same_at_the_closest_zoom`.
