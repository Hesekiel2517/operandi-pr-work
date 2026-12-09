# operandi-alembic

Safe Rust over a small C shim (`shim/`) to the vendored Alembic library
(`vendor/`, BSD-3-Clause). Reads the transform hierarchy (each node's
matrix relative to its parent) and every polygon and subdivision mesh at
its first sample, each mesh in its own space under its node; writes
transform nodes and polygon meshes. Ogawa archives only (HDF5 is not
built in).

- API: `read(path) -> Archive { nodes, meshes }` and
  `write(path, nodes, meshes)` in `src/lib.rs`. Matrices are Alembic's
  row-vector layout, which is what `glam::DMat4::from_cols_array` reads.
- Used by: `operandi-core/src/interchange/abc.rs`.
- Built by `build.rs` with the C++ compiler; no extra setup.
- Tests: this crate's own (`write_then_read_*`), and core's
  `tests/abc_hierarchy.rs` and `tests/abc_normals.rs`.
- Changing the shim means changing both `shim/` and the `extern` block in
  `lib.rs`; keep every C++ exception inside the shim.
