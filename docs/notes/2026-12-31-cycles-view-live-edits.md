## What's new

- **Cycles in the viewport**: meshes no longer disappear while you edit them. The last picture stays up until the next one is ready, and on scenes too heavy for that the view uses regular shading until you pause.

## Build log

- Meshes left the Cycles view during a drag (Jason, 2026-12-31).
  `render/cycles_view.rs`: every scene change dropped the picture and any on
  its way, and an empty one covered the raster fill meanwhile. A drag changes
  the scene faster than Cycles draws, so the view stayed empty. Now a quick
  edit keeps the picture, waits for one picture per restart (as orbiting
  does), and hands over to the regular shading once the picture is 300 ms
  behind the edit (`EDIT_LAG`), until Cycles draws an edit within 150 ms
  again. The empty cover picture is gone. While the regular shading stands
  in, Wireframe groups (new views' inactive meshes) keep a surface.
  Timing: ignored test `cycles_view_edit_drag_timings`.
