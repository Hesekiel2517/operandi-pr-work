# `solid_sketch/`: Solid Sketch (core)

Solid Sketch builds a closed quad cage from a tree of nodes, each a soft
box. The code is in the owner file `../solid_sketch.rs`; this folder
holds its `tests.rs` (spec section 11, tests 1-11c).

The interactive tool session, symmetry and the data kept with the mesh
are in [`curve_tools/`](../curve_tools/README.md)
(`solid_sketch_editor.rs`, `solid_sketch_symmetry.rs`,
`solid_sketch_store.rs`).

Tests: `cargo test --locked --workspace -- solid_sketch`, and
`tests/solid_sketch_tool.rs`, `solid_sketch_symmetry.rs`.
