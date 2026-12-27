## Build log

- `Placement::of` in `materials/shader_eval/placement.rs` is three functions
  now (`planar` and `faces` moved out), so how a picture lands on a surface
  can change on its own. Code moved only; every placement is the same
  (existing tests).
