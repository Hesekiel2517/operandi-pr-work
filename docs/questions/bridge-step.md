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
- **BMO-Q03 (open, being measured).** Curve mode where an end tangent comes out
  zero. Measured: with none at the second section the column runs straight
  (`p4-bridge` in LXO-MESH-OPERATIONS). Not measured: none at the first
  section, and Smooth. Those keep their curve (`edges/bridge.rs`, 2026-12-31).
