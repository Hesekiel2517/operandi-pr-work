# Bridge as a Mesh Stack step

Rules: BRIDGE-OPERATION-POLYGONS.md (BMO-01..20).

- **BMO-Q01 (open).** Which point the reference starts from when it joins two
  islands of 2 x 1 polygons: its result came out half a turn twisted, in the
  tool as well (BMO-12). Operandi keeps the least twisted pairing, which is
  straight there (`meshop_bridge_polygons.rs`, 2026-12-29).
- **BMO-Q02 (answered 2026-12-31, LMO-08).** An LXO file names Selection
  Type with a number of its own (BMO-03): a four-letter code, `POLY` for
  polygons. The import of Mesh Operations reads it
  (`lxo/mesh_stack_import.rs`).
