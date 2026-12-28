## What's new

- The pointer shows your selection mode: over a 3D view it is a crosshair
  with a small dot, line or polygon in **Vertices**, **Edges** and
  **Polygons**, and the plain arrow in **Items**.

## Build log

- Selection mode pointers (Jason, 2026-12-28; branch mode-pointers).
  `input_devices/mode_pointer.rs` draws them, `viewport/view_overlays.rs`
  `selection_mode_pointer` picks one. Navigation pointers win (NC-29), and so
  does any pointer another control asks for. The vendored egui-winit's
  pointer requests now name their window. Tests: `mode_pointer_tests.rs`,
  `each_mode_has_its_own_mark_beside_the_same_crosshair`,
  `a_custom_pointer_request_lasts_one_frame`. Tools, Materials, Center, Pivot
  and UV views keep today's arrow until measured
  (docs/questions/mode-pointers.md). Not hand-checked on macOS or Windows.
