## What's new

- **Mesh Paint** can copy one mesh you pick, or a random mesh from a group for each copy. The meshes you copy can stay hidden.

## Build log

- Geometry Source gains Specific Mesh (#2211, MPS-04) and Random from Group (#53). `painting/mesh_paint.rs` `mesh_paint_sources`, rows in `painting_ui/mesh_paint_form.rs`. Tests: `tests/mesh_paint_spec.rs`, `mesh_paint_tests.rs`, `mesh_paint_form_tests.rs`. Open: docs/questions/mesh-paint-source.md. Not hand-checked.
