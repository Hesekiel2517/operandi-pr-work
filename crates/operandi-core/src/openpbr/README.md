# `openpbr/`: the material model (core)

OpenPBR Surface 1.1.2 is Operandi's material model. The code is in the
owner file `../openpbr.rs`; this folder only holds its `tests.rs`.

`openpbr.rs` keeps three tables, all from public documentation:

- `Param`: every OpenPBR input with its type and default.
- `CHANNELS`: each Material panel channel's OpenPBR identity, or
  "Operandi-only".
- `cycles_target`: where each OpenPBR input lands on Cycles' Principled
  BSDF.

`from_material` and `to_material` convert constants both ways for
MaterialX. The render path still goes through
`shader_eval::Surface::principled`, which stays the reference; a test
holds the two routes to Cycles to each other.

- Used by: [`materialx/`](../materialx/README.md),
  [`materials/`](../materials/README.md).
- Test: `cargo test --locked --workspace -- openpbr::`.
- Lengths are in metres.
