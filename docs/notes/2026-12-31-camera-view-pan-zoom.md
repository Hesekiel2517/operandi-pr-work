## What's new

- **2D Pan/Zoom** in the **Camera** view menu: zoom and pan inside a camera's picture without moving the camera. The model and the Background Image stay lined up, and the render, **Undo** and your scene don't change.

## Build log

- 2D Pan/Zoom (#2551, no equivalent in the reference): `view/pan_zoom_2d.rs`, commands `operandi.view3d.panZoom2d` and `resetPanZoom2d`. Zoom is a longer view lens; pan is an off-centre picture (`Camera::view_shift`, sent in `camera_uniform`'s right.w and up.w), so the eye never moves. Every shader and view test that places points now reads those two numbers, which also makes backdrops, onion skins, particles, splats, volumes and morph cages follow Progressive Anti-aliasing's and Depth of Field's offsets. Tests: `pan_zoom_2d_tests.rs`. No default key.
- Live kit renderers get an optional `shift` in their `view` line; `kits/hydra/helper` reads it. The helper change isn't built or tested here, and an older helper ignores it (its picture then doesn't follow a pan).
