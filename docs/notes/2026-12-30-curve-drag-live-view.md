## What's new

- **Graph Editor**: the 3D view follows while you drag a key or a handle, instead of jumping there when you let go. It works during playback too.

## Build log

- Live 3D view for curve drags (asked for by iKnut; Jason, 2026-12-30). While
  a key or handle drag is held, `Editor::scene` holds the curves the drop
  would leave, posed (`anim/curve_drag_preview.rs`), with no history; the
  graph works on the scene from the press, which is swapped in while it draws.
  Release runs the same one command as before; Esc, focus loss, any other
  command, a scene switch or the graph closing puts the scene back.
- Moved items draw through their matrices, as in a scrub
  (`WorldFrame::keys_move_items`). `anim/drag_pace.rs` leaves two thirds of the
  time to the graph when moving the view is slow (playback's rule, #768).
- Box Scale, Shift-drag scaling, drop copies and Retime drags still change
  the curve and the view on release only: they have no curve preview either.
- Tests: `tests/curve_drag_preview.rs`, `nodes/graph_editor_mouse_tests.rs`,
  `anim/curve_drag_frames_tests.rs` (timings: `curve_drag_frames`). Not
  hand-checked.
