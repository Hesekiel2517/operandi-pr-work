## What's new

- Hovering over or selecting an item in an enlarged live renderer view keeps the outline around its edges. Sloping surfaces no longer fill with stray outline dots or let patches of grid show through.

## Build log

- Reconstruct projected depth between live samples in `graphics/storm_gpu.rs` for the item silhouette mask (UIC-316) and grid. `enlarged_live_depth_follows_the_plane_and_keeps_thin_occluders` checks the depth attachment. Checked rollover and selection in a macOS window with a renderer kit.
