## What's new

- **Surface Generator** copies on a subdivided mesh stand on the smooth surface instead of floating beside it.

## Build log

- Surface Generator on subdivision polygons (#2790, RP2-Q05, branch surface-generator-subdivision). `duplication/surface_generator.rs` `cached` spreads the points over the display surface; ids still name the cage's polygon and sample. Renders use the display level too, so a mesh with a finer render level is a little off its copies there. A mesh used as the Point Source itself still gives its cage points. Tests: `surface_generator::copies_stand_on_the_smooth_surface_of_a_subdivided_source`, `plain_polygons_beside_smooth_ones_keep_their_copies`. Not hand-checked.
