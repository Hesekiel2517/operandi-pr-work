## What's new

- Painting or editing a **weight map** with **Show Weightmaps** on is faster on big
  meshes, and so is picking another map: only the weights go to the graphics card
  again, not the whole mesh.

## Build log

- The mesh whose weights are edited names its points to the graphics card, which
  looks their weights up in the list the falloff's shading uses
  (`gpu_scene/looked_up_weights.rs`, `gpu/point_values.rs`). A changed weight used to
  build and send the whole mesh again.
- There is one list, so one mesh has it: the last one whose weights changed. The
  others carry their weights as before, and so does every mesh while UV distortion
  shows. A falloff takes the list while it shows.
- The colours are the same: `looked_up_weights_tests.rs` compares the pictures. No
  guide change needed. The Vertex Map shading style still builds the mesh again.
