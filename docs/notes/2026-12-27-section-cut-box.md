## What's new

- **Section Cut** (Items list, **Add Item > Volumes**): a box that cuts
  through everything in the render and fills the cut, to show a building or
  a machine from the inside. The meshes stay whole. Give it a material of
  its own for cut faces in one colour.
- A material's **Clip Enable** now works: off, Section Cuts leave it whole.

## Build log

- Section cuts step 1 (the box), spec SECTION-CUTS v1 part A, branch
  section-cut-box. Item: core `scene_items/section_cut.rs`. Geometry:
  `slicing/box_cut.rs`, `section_fill.rs`. Render: `operandi-cycles`
  `section_cut.rs`, in `scene_meshes_of`, so the preview and kit renderers
  get it too. No Cycles interface change.
- A real solid cut, not the reference's per-ray one; where that differs
  and what isn't measured: `docs/questions/section-cuts.md`.
- A cut mesh keeps the blur of its movement but not of its changing shape.
- Tests: `section_cut_geometry`, `section_cut_items`, `section_cut_tests`.
  No Cycles picture rendered yet, not hand-checked
  (`docs/SECTION_CUT_GUI_QA.md`). The icon is the Boolean one until the
  icon studio renders its own.
