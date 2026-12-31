## What's new

- **Deformers tab** in the Setup set: put a Transform, Rotation, Bend, Twist, Magnet, Lattice or Morph deformer on the selected meshes with one click. Its effector is selected right away, ready to move, and a selected weight map limits it. Bind and MDD File are there too.

## Build log

- Deformers tab (Jason, 2026-12-30: "lets get those going"), from DEFORMERS.md
  (DFT-01..14). Core `meshops/add_deformer.rs`: `Command::AddDeformer` and
  `Command::AddLattice`, one undo step each. Commands `item.addDeformer`,
  `weightMap.addDeformer` and `deform.lattice.create` have the reference's names
  and arguments. App `items/deformers_tab.rs`: button state and the Lattice
  window; the buttons are `toolbox.setup.deformers.json`.
- Two selected meshes get a step each and share one effector item (DFT-03,
  DFT-06).
- A lattice from the tab goes under its mesh and starts as the mesh's box
  (DFT-14). One from the Mesh Ops list is unchanged.
- Ours: Transform with nothing selected gives a message (DFT-07); with an
  effector selected, a button works on the mesh it deforms; after Transform the
  step is picked too; the control points keep our name, Lattice Point; a flat
  mesh gets a lattice 1 mm thick; with several meshes Lattice takes the last
  one picked; at most 15 parts a side; MDD File opens the cache command we had.
- Open: `docs/questions/deformers-tab.md`.
- Tests: `tests/add_deformer.rs`, `deformers_tab_tests.rs`.
- Every button has a rendered icon (`deformer-*`).
