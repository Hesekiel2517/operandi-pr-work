## What's new

- **Mesh Paint** can copy one mesh you pick, the selected mesh itself, or a random mesh from a group for each copy. The meshes you copy can stay hidden. Geometry, instances and Instancer each remember their own choice.

## Build log

- Geometry Source gains Specific Mesh / Specific Item and Active (#2211, MPS-01..49 version 3) and Random from Group (#53). All BG Layers and Random BG Layer are now All BG and Random BG (MPS-01). What each variant copies is remembered in `painting_ui/mesh_paint_memory.rs`, the pick per scene. `painting/mesh_paint.rs` `mesh_paint_sources`, rows in `painting_ui/mesh_paint_form.rs`. Tests: `tests/mesh_paint_spec.rs`, `mesh_paint_tests.rs`, `mesh_paint_form_tests.rs`. Open: docs/questions/mesh-paint-source.md. Not hand-checked.
