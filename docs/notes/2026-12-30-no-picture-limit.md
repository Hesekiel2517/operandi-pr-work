## What's new

- The 3D view shows **every picture in your scene**, however many there are.
  It used to stop at 64 and draw the rest as one flat color.
- If a scene's pictures won't all fit on the graphics card, the 3D view
  shrinks the biggest ones by itself until they do. Your files and your
  renders keep the full size, and a picture you are painting on isn't
  shrunk.

## Build log

- `picture_stacks.rs`: pictures of one size lie in one array texture, and the
  fill shader reads (stack, layer). Twelve stacks are bound whatever the scene
  has, because every draw pays for every texture bound (64 separate ones were
  21 to 30% slower on the Mac, #2955). `Plan` places them; more sizes than
  stacks share one, stretched. Replaces `image_slots`, `room_for`,
  `make_room` and `remake_scene_layouts`.
- Pictures read as plain numbers (`gpu_scene/picture_reads.rs`) have stacks of
  their own: a texture decodes sRGB for all its layers or for none. A picture
  read both ways is on the card twice, as before. `plan_pictures` goes by each
  layer's effect; a read it didn't expect gets a place late (`Plan::add`).
- The layer is a parameter, not code (`shader_wgsl.rs` `Picture::Layer`), so
  materials that differ only in their pictures share one shader function.
- Memory: the pictures get two fifths of what the viewport may use
  (`Room`), 2 GB when the card doesn't say. Over that, pictures over 2048,
  then 1024 and so on are halved, all alike. One stack is 1 GB at most.
- Mip levels are made on every processor core and sent 256 MB at a time.
- Blender (looked at 2026-12-30) binds each material's own pictures, up to 64
  a material on a Mac; we draw an item's materials in one go, so that would
  mean a draw per material.
- Tests: `picture_stacks_tests.rs` (places, and pixels read back after
  pictures come, go, move and are painted on), `many_pictures_tests.rs`
  (200 pictures each in its place, 500 tried by hand; pictures shrink on a small card).
- Still true: a picture is loaded in the frame that first needs it, so
  opening a scene with hundreds of big ones waits for them.
- `scripts/test-parts.py`: GitHub's Linux test build hung twice on this branch.
  Core and core's own tests, compiled side by side, need more than its 16 GB
  (seen here with the same settings). The build now takes four rounds that
  keep the big programs apart.
