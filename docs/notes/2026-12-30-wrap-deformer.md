## What's new

- **Wrap**, in the Deformers tab: bend a detailed mesh with a simple closed mesh around it. Move the cage's points and the mesh inside follows.

## Build log

- Wrap (Jason, 2026-12-30: "lets get those going"), from DEFORMERS.md (DFT-15,
  DFT-20..29). Core `meshops/meshop_mesh_wrap.rs`: the step Mesh Wrap
  (`deform.meshWrap.item`), next to the older Wrap step, which sticks points to
  a surface, and the Cage Deformer, which follows the cage as an item too.
  `deform.wrap.create` has the reference's name and arguments; bare, it opens
  the window.
- New saved data: `scene-features/mesh_wrap.feature`.
- Ours: the result is worked out exactly, so there is no Precision (`level` is
  accepted and not used); points outside the cage stay; an open cage or one
  with mixed polygon directions gets a message and bends nothing; polygons with
  more than four points use our own triangles; the step is picked afterwards
  and the mesh stays selected; the cage isn't switched to wireframe.
- Open: `docs/questions/deformers-tab.md` (DFT-Q2, DFT-Q6).
- Tests: `tests/mesh_wrap.rs` (the measured table among them),
  `deformers_tab_tests.rs`.
