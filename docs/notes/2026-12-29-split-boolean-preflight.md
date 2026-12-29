## Build log

- Split `preflight` (`slicing/boolean.rs`) into the edge check, the
  triangles and the edges to select for a crossing, before the Boolean
  hard-case fixes. No behaviour change; the Boolean and drill tests are the
  old-against-new check.
