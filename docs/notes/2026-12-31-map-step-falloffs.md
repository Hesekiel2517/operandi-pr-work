## What's new

- **Falloffs** now work on the Mesh Stack's **Set Weight**, **Set RGB**, **Set Edge Weight**, **Set Seam**, **UV Relax** and **UV Unwrap and Relax** steps. Before, these steps ignored them.

## Build log

- GitHub #3074, measured rules MFO-05..53. The values are multiplied by the falloff, not blended from the old ones; the UV steps blend from old to relaxed (`relax_mesh` could already weigh its result).
- Set RGB shows **Alpha Uses Falloff**. Create UV Map, UV Unwrap and Set Vertex Normals ignore falloffs as measured, and their row's note now says so.
- Saved scenes: a stack that already had a falloff on one of the six steps looks different now, because the falloff works.
- Not built or ours: `docs/questions/map-step-falloffs.md`. Tests: `crates/operandi-core/tests/map_step_falloffs.rs`. Not hand-checked.
