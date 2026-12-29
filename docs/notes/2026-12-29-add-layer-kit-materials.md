## What's new

- **Add Layer** in the Shader Tree lists the materials and nodes of every
  renderer kit you have turned on, sorted into the kit's own folders, with
  a filter for long lists. They go into the selected Material Group.
- On a Material Group's board, **Tab** or **Add Node…** opens the **Add
  Node** browser, with kit nodes in it and in its search.
- Kit materials and nodes show which kit they belong to, in the browser, the
  Shader Tree and on the board.
- **Tab** with the pointer over a node graph opens its Add browser. It used
  to switch the mesh to Sub-D there.

## Build log

- `add_browser::tab_pressed_over_graph`: the input hook kept a bound Tab for
  the input map, so no graph (material, Mesh Stack, preset, board) got it.
- Kit kinds in Add Layer and on the material board (branch
  add-layer-kit-materials; UIC-03, UIC-10, UIC-42, UIC-160).
  `kits/kit_material_menu.rs` sorts them by the kit's `[[menu]]` paths, so
  the manifest has no new field; `kit_material_ui.rs` draws the sub-menus,
  `nodes/board_add.rs` the browser. `operandi.shader.create` takes `x:` and
  `y:`. Tests: `kit_layer_add_tests.rs`, `kit_materials.rs`,
  `kit_material_nodes.rs`.
