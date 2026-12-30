# Bridge as a Mesh Stack step

Rules: BRIDGE-OPERATION-POLYGONS.md (BMO-01..20).

- **BMO-Q01 (open).** Which point the reference starts from when it joins two
  islands of 2 x 1 polygons: its result came out half a turn twisted, in the
  tool as well (BMO-12). Operandi keeps the least twisted pairing, which is
  straight there (`meshop_bridge_polygons.rs`, 2026-12-29).
- **BMO-Q02 (open).** An LXO file names Selection Type with a number of its
  own (BMO-03). Operandi doesn't read Mesh Operations from LXO files yet, so
  nothing uses it (2026-12-29).
