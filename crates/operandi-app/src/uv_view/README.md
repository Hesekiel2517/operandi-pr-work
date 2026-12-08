# `uv_view/`: a view in UV space (app)

Any view can show UV space instead of 3D (View > UV View): U right, V up,
the 0-1 tile as the texture's home. The owner file `../uv_view.rs` draws
the active mesh's UV map and handles selection there; this folder's
`tools.rs` runs Element Move, Smooth and Slide in a UV view.

- `uv_cache.rs` keeps the map's polygons, seams, wire and overlays per
  mesh version, so frames that change nothing don't work them out again.
  For small edits on a fully mapped mesh, `uv_patch.rs` updates the moved
  polygons and their edge users. A change in seam classification, such as
  sewing a seam, sends the edit through the full geometry builder.
- `uv_layers.rs` turns them into GPU layers and `uv_gpu.rs` draws those
  inside egui's render pass; without a graphics card the view falls back
  to egui shapes for the polygons in view.
- `speed_tests.rs`: regression tests and the opt-in big-mesh speed probe.

See [`uv/`](../uv/README.md) for the UV editor and tools.
