# Edge Slide as a Mesh Stack step

Rules: LXO-MESH-OPERATIONS.md (LMO-121, scenes `p4-edgeslide*`).

- **SL-Q19 (open, being measured).** What the step does to the UVs when it names
  a UV map. Measured: the points stay where they are. The UVs stay too until
  this is answered (`meshops/meshop_edge_slide.rs`, 2026-12-31).
- **SL-Q20 (open, being measured).** Which side a positive **Percent** slides to
  when the chosen edges turn a corner. SL-02's rule (towards the origin)
  picks the other side in the measured scene, so it holds for straight
  chains only. Meanwhile nothing changed.
- **SL-Q21 (open, being measured).** **Duplicate** round a corner: the corner
  point has no edge to slide along on the measured side, and the rows in
  between aren't joined across the corner. Today the step says it can't.
