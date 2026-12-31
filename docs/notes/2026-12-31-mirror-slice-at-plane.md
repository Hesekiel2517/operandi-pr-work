## What's new

- **Mirror** can cut the mesh at its plane first: tick **Slice at Plane** and choose which side to keep with **Keep Side**. The two halves then meet exactly, with nothing overlapping. It's in the tool and in the Mesh Stack's Mirror step, and starts off.

## Build log

- Issue #1701 (branch mirror-slice-at-plane). `duplication/mirror_slice.rs`
  `slice_source` cuts with Polygon Slice's `plane_cut`, then drops the far
  part; `scene-features/mirror_slice.feature`. Tests: `tests/mirror_slice.rs`,
  `mirror_slice_rows_reach_the_tool`. Operandi's own choices, not measured
  against anything: a curve across the plane stays whole, a cut that would
  leave nothing is refused, and item copies aren't cut. Not hand-checked.
