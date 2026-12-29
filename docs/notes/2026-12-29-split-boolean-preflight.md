## Build log

- Split `preflight` (`slicing/boolean.rs`) into the edge check, the
  triangles and the edges to select for a crossing, before the Boolean
  hard-case fixes. No behaviour change; the Boolean and drill tests are the
  old-against-new check.
- Split `evaluate` (`meshblend/evaluate.rs`): `prepare` sorts out the
  sources. No behaviour change; the MeshBlend tests cover it.
