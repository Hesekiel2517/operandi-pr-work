## What's new

- **Shader Tree**: drag a texture onto another texture or a **Material** to
  make it that layer's mask. Drag it out again to stop masking.
- **LXO scenes and material presets**: a mask nested in a layer now comes in
  and masks it. Before, it was left out of scenes.
- **Layer Mask** textures: two in a row now both count, colored pictures
  mask by their brightness and ignore their alpha, and **Blend Mode** works.
- **LXO scenes**: every picture is looked for where the scene last saw it.
  Before, that worked only for the first one.

## Build log

- Nested layer masks (nested-masks spec v3, NMK-01..38, branch
  nested-layer-masks). `shader_tree/nested_mask.rs`, `shader_eval/fold.rs`
  `layer_mask`, `lxo/shading_import.rs` and `preset/lxp.rs` `nested_masks`.
  Tests: `nested_mask_tests.rs`, `nested_masks_come_in_with_the_layer_they_mask`,
  `a_texture_dropped_on_a_texture_becomes_its_mask`. Our own
  choices: NMK-15 (no mask on shaders and outputs), 21 (a command that nests a second mask takes the old one out,
  one undo), 34, and a mask on an Occlusion layer is refused. Pictures from
  before the texture measurements read as before. The short MaterialX
  export lists a nested mask as left out. Cloud renders of the research
  scenes match the measured values. Open: docs/questions/nested-masks.md.
  Not hand-checked.
- LXO file references: one `FLAT` record for each file (`flat_record` in
  `lxo/texture_import.rs`). The reader took the whole chunk as one, so only
  the first picture got its recorded path. Test:
  
  `pictures_are_found_beside_the_scene_or_where_it_saw_them`.
