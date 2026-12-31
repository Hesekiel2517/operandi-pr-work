## What's new

- In the **Vertex Map** view style, painting or editing a weight map or a color map
  is faster on big meshes, and so is picking another map: only the colors go to the
  graphics card again, not the whole mesh.

## Build log

- The mesh whose map is edited names its points in its corners' vertex-map color, and
  the graphics card looks the colors up in a list of its own, four bytes a point
  (`gpu_scene/looked_up_colours.rs`, `gpu/point_values.rs`). It builds on the list for
  Show Weightmaps (branch weight-maps-on-card) and works beside it.
- One mesh has the list: the last one whose map changed. The others carry their colors
  as before, and so does a mesh whose map has values per corner, or with more than
  16.7 million points or polygons.
- The colors are the same: `looked_up_colours_tests.rs` compares the pictures. No guide
  change needed. UV distortion colors still build the mesh again.
