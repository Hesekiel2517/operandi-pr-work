## What's new

- Scenes with **many decals or image maps** (a pinball playfield, say) no
  longer smear one picture's colour over the whole surface in the 3D view.
  It now shows up to 64 different pictures at once instead of 12, and any
  past that show as their average colour in their own place.

## Build log

- #2928: a surface needing a 13th picture lost its whole per-pixel program
  and drew in the one colour the tree gives at the mesh's origin, so the
  decal over the origin covered everything. `shader_wgsl.rs` `Picture`: an
  image without a slot is a flat colour, still cut off at its edges.
  `material_gpu.rs` `image_slots`: the most a card has room for (12 to 64;
  OpenGL stays at 12). `room_for`: a scene gets only what it needs, 12
  first, then 24, 48, 64; crossing a step makes the scene layouts and the
  pipelines using them again (gpu.rs `remake_scene_layouts`).
- Why not 64 for everyone: every draw pays for every slot. On the Mac, 64
  slots turned 2,000 parts 21% slower and 5,000 copies 23% slower; 12 slots
  matched `main`.
- Tests: `many_pictures_tests.rs`,
  `images_without_a_slot_draw_flat_in_their_place`,
  `image_slots_follow_the_graphics_card`.
- `the_view_draws_each_decal_in_its_place` draws 12, 14 and 70 decals. It
  passed with a software graphics driver; `OPERANDI_KEEP_PICTURES=<folder>`
  keeps its pictures and scenes.
- Not checked with the reporter's own scene (we don't have it), and not
  hand-checked on a screen.
- Still falls back to one colour: a surface whose program passes
  `MAX_STATEMENTS` (4,000 lines).
