# `splats/`: Gaussian splat clouds (core)

Reading 3D Gaussian Splatting `.ply` files, deforming a splat cloud
through a proxy mesh, cleanup filters (opacity, size, colour, floaters,
crop), and back-to-front sorting for drawing.

- `splat_cloud.rs`: the reader.
- `splat_deform.rs`: deforming through a proxy.
- `splat_filter.rs`: cleanup filters.
- `splat_sort.rs`: draw order with culling.

The item itself is `scene_items/splat_item.rs`; deformers on splats are
`meshops/splat_stack.rs`; drawing is in the app's `graphics/`.

Tests: `tests/gaussian_splats.rs`, `splat_items.rs`, `splat_deformers.rs`.
