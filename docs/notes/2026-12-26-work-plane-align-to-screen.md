## What's new

- **Align to Screen** in **Work Plane Settings**: with the automatic work
  plane, points you click with the Pen, the curve tools, Create Vertex and
  similar land on a plane facing you. The **Work Plane** button shows a star
  while it's on. Command: `operandi.workPlane.alignToScreen`.
- **Show Pivots** and **Show Centers** in **Viewport Properties >
  Visibility**: see items' pivots and centers in a view while you model
  (None, Selected or All).
- **Use Shader Tree** and **Use Texture**, under **Performance** there: show
  one view's surfaces in plain grey, or in their materials' own colours.

## Build log

- Grid settings spec v3, GS-40 to 40d; builds on
  work-plane-align-screen-bookmarks. `viewport/align_to_screen.rs`.
- An app setting (Units preferences), never in the scene.
- Shapes, Solid Sketch and tool centres keep the automatic plane; not
  measured: `docs/questions/work-plane-align-to-screen.md`.
- GS-44, GS-45: saved per 3D view (`Drawing`), so never in the scene. The
  marks are Pivot and Center mode's (`item_frame_markers.rs`). The switches
  are bits in the Look uniform (`Look::left_out`), read by
  `op_leaves_out`; the untextured colours were already on the card for Lux's
  own Use Textures. Open: `docs/questions/view-marks-and-material-switches.md`.
- Tests: `align_to_screen_tests.rs`, `item_frame_markers.rs`,
  `viewport_properties/tests.rs`, and a drawn picture of each switch in
  `viewport_transparency_capture_tests.rs` (software graphics). Not checked by hand on a Mac.
