## What's new

- **See a morph against the mesh.** Viewport Properties > Active Meshes > **Morph Cage**: with a morph picked, **Cage** keeps the mesh's own shape solid and draws the morphed one over it, with lines from each point's old place to its new one.

## Build log

- Morph cage (Jason, 2026-12-30: "lets get those going"), from MORPH-PUSH.md
  (MCG-06..11, MCG-14..18). Settings per view: `view/morph_cage_look.rs`,
  rows and `operandi.view3d.morph*` commands in
  `view/viewport_properties/morph_cage.rs`; saved with the layout, not the
  scene.
- `viewport/morph_cage.rs` hands the view the unmorphed mesh to draw solid and
  adds the morphed one's fill, edges and lines, drawn by the graphics card
  (`graphics/morph_cage_gpu.rs`; the fill reuses the onion skins' renderer).
  Everything the pointer works on already was the morphed shape.
- Ours: Shade and Wireframe really switch something (they did nothing in the
  reference, MCG-10); box and lasso work on the morphed shape; a mesh with
  deformers or a Mesh Stack draws as usual (`docs/questions/morph-push.md`).
