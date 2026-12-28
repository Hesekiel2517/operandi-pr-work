## What's new

- Smoothed meshes (`Tab` and `Shift+Tab`) play much faster when a morph,
  rig or cloth moves the whole mesh.

## Build log

- A small smooth mesh most of whose points moved draws as patches on the
  graphics card from then on, until its polygons change
  (`subdivision_view.rs` `moves`, branch smooth-mesh-playback-speed); its
  stored surface was worked out and sent again whole every frame. Meshes
  with creases, locked polygons or a procedural layer stay stored: their
  patches look different. The wire of such patches never fades
  (`PatchNet::steady_wire`), as a stored surface's never does.
  `PatchState::update` places everything again on every core when most
  points moved. Tests: `moving_patches_tests.rs` (the picture test needs a
  graphics device, so cloud CI skips it),
  `moving_every_point_matches_a_full_build`; timing: `morph_frames`. Not
  hand-checked.
