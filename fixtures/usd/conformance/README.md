# USD export conformance samples

Operandi's own exports of a representative set of scenes (issue #226),
written by `crates/operandi-usd/src/conformance_tests.rs`: animation (the
bouncing ball), curves, a hierarchy with hidden items, Mesh Instances and a
PointInstancer, every light type with a camera, Preview Surface and
MaterialX materials with textures, a mesh with UV sets, subsets, parts and
maps, and a skinned arm.

- Cloud CI checks them with OpenUSD's validators from `usd-core`:
  `python3 scripts/usd-conformance-check.py fixtures/usd/conformance/*.usda`.
- On the Mac, `cargo test -p operandi-usd --features usd conformance`
  validates fresh exports through Operandi's own OpenUSD and fails when
  these copies are out of date. Rewrite them after a deliberate export
  change with
  `OPERANDI_USD_CONFORMANCE_UPDATE=1 cargo test -p operandi-usd --features usd committed_samples`.

docs/USD_CONFORMANCE.md says how to open them in other programs.
