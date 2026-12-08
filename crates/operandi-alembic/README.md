# operandi-alembic

Safe Rust over a small C shim (`shim/`) to the vendored Alembic library
(`vendor/`, BSD-3-Clause). Reads polygon and subdivision meshes at their
first sample, in world space; writes polygon meshes. Ogawa archives only
(HDF5 is not built in).

- API: `read(path)` and `write(path, meshes)` in `src/lib.rs`.
- Used by: `operandi-core/src/interchange/abc.rs`.
- Built by `build.rs` with the C++ compiler; no extra setup.
- Tests: core's `interchange/tests.rs` writes and reads archives
  (`cargo test --locked --workspace -- interchange::`).
- Changing the shim means changing both `shim/` and the `extern` block in
  `lib.rs`; keep every C++ exception inside the shim.
