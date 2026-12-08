# operandi-core

The model: meshes, the scene and its items, selection, every modelling
operation, commands, the undo history, shading data and file formats. No
window, GPU or OS code, so all of it is testable headless. About 500k
lines in 37 area folders.

## Read these first, in this order

1. [`geometry/`](src/geometry/README.md): the mesh. Everything builds on it.
2. [`scene_items/`](src/scene_items/README.md): the scene and its items.
3. [`editor/`](src/editor/README.md): the `Editor`, `Command` and how a
   tool runs. This is the heart of core.
4. [`commands/`](src/commands/README.md) and
   [`command_registry/`](src/command_registry/README.md): how every edit
   arrives, is undone and is saved.
5. [`tools/`](src/tools/README.md): the tool card and the shared tool
   lifecycle.

After that, read only the area you are working in.

## Areas

Each folder has a README with its main files, how it fits, how to test
it and its gotchas. Sizes are rough line counts on 2026-12-01.

| Area | What it is | Size |
|---|---|---|
| [`anim/`](src/anim/README.md) | Animation data | 8k |
| [`bake/`](src/bake/README.md) | Texture bakes from geometry | 2k |
| [`cable/`](src/cable/README.md) | Cable geometry, growth and simulation | 11k |
| [`command_registry/`](src/command_registry/README.md) | The table of every command | 10k |
| [`commands/`](src/commands/README.md) | Running commands, undo and saving | 9k |
| [`curve_tools/`](src/curve_tools/README.md) | Curves, patches, pens, sketches and text | 10k |
| [`deformers/`](src/deformers/README.md) | Falloffs, Deform tab tools and Tweak | 6k |
| [`duplication/`](src/duplication/README.md) | Duplicate tab, instances and replicators | 5k |
| [`edges/`](src/edges/README.md) | Edge tools | 11k |
| [`editor/`](src/editor/README.md) | The Editor, its commands and the live tool | 8k |
| [`geometry/`](src/geometry/README.md) | The mesh and its storage | 5k |
| [`interchange/`](src/interchange/README.md) | Import and export formats | 13k |
| [`kits/`](src/kits/README.md) | Optional add-ons | 9k |
| [`lxo/`](src/lxo/README.md) | LXO scene import and export | 11k |
| [`materials/`](src/materials/README.md) | Shader tree, materials and shading | 20k |
| [`materialx/`](src/materialx/README.md) | MaterialX graphs | 11k |
| [`meshblend/`](src/meshblend/README.md) | MeshBlend live booleans | 5k |
| [`meshops/`](src/meshops/README.md) | The Mesh Stack and the evaluation graph | 34k |
| [`nodes/`](src/nodes/README.md) | Node materials and the node view | 7k |
| [`openpbr/`](src/openpbr/README.md) | The material model | 1k |
| [`painting/`](src/painting/README.md) | 3D painting | 6k |
| [`polygons/`](src/polygons/README.md) | Polygon and vertex tools | 26k |
| [`preset/`](src/preset/README.md) | Presets, the content library and material conversion | 13k |
| [`primitives/`](src/primitives/README.md) | Primitive shapes | 4k |
| [`render/`](src/render/README.md) | Cameras, lights, environments and render settings | 12k |
| [`rigging/`](src/rigging/README.md) | Rigs, skeletons, skins, IK, muscles and Auto Rig | 21k |
| [`scene_items/`](src/scene_items/README.md) | The scene, its items and identities | 17k |
| [`sculpting/`](src/sculpting/README.md) | Sculpting, multires and remeshing | 8k |
| [`selections/`](src/selections/README.md) | Selection, sets, locks and hides | 6k |
| [`slicing/`](src/slicing/README.md) | Slices, booleans, Dicer and Drill | 8k |
| [`solid_sketch/`](src/solid_sketch/README.md) | Solid Sketch | 0k |
| [`splats/`](src/splats/README.md) | Gaussian splat clouds | 1k |
| [`subdivision/`](src/subdivision/README.md) | Subdivision surfaces | 3k |
| [`tools/`](src/tools/README.md) | The tool lifecycle | 4k |
| [`transforms/`](src/transforms/README.md) | Transforms, action centres and symmetry | 9k |
| [`typeop/`](src/typeop/README.md) | Rich Text and Text Modifier | 4k |
| [`uv/`](src/uv/README.md) | UV maps and UV tools | 9k |

`lib.rs` re-exports every area's modules under their old names, so
`crate::<module>` still works; new code can name `crate::<area>::<module>`.

## Tests

Core's integration tests are one test program, `tests/all.rs`, with one
file per tool or spec in `tests/`. Run one file with
`cargo test --locked --workspace -- <file>::`. A new `tests/*.rs` file
needs its two lines in `all.rs` (sorted); `every_test_file_is_listed`
names them if you forget.

## Data that ships with core

- `presets/`: factory tool presets and drag controls (TOML).
- `materialx/`: the bundled MaterialX node definitions (Apache-2.0).
