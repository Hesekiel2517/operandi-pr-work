## What's new

- **Shader Tree**: drag a texture onto another texture or a **Material** to
  make it that layer's mask. Drag it out again to stop masking.
- **LXO scenes and material presets**: a mask nested in a layer now comes in
  and masks it. Before, it was left out of scenes.
- **Layer Mask** textures: two in a row now both count, colored pictures
  mask by their brightness and ignore their alpha, and **Blend Mode** works.

## Build log

- Nested layer masks (nested-masks spec v2, NMK-01..34, branch
  nested-layer-masks). `shader_tree/nested_mask.rs`, `shader_eval/fold.rs`
  `layer_mask`, `lxo/shading_import.rs` and `preset/lxp.rs` `nested_masks`.
  Tests: `nested_mask_tests.rs`, `nested_masks_come_in_with_the_layer_they_mask`,
  `a_texture_dropped_on_a_texture_becomes_its_mask`. Our own choices, since
  the spec leaves them to us: NMK-15 (refused drops), 21 (a replaced mask
  goes, Undo brings it back), 32 (the effect shown while nested), 33, 34. An
  Occlusion layer takes no mask. Pictures from before the texture
  measurements read as before. The short MaterialX export lists a nested
  mask as left out. Open: docs/questions/nested-masks.md. Not hand-checked.
