## What's new

- **Align to Screen** in **Work Plane Settings**: with the automatic work
  plane, points you click with the Pen, the curve tools, Create Vertex and
  similar land on a plane facing you. The **Work Plane** button shows a star
  while it's on. Command: `operandi.workPlane.alignToScreen`.

## Build log

- Grid settings spec v3, GS-40 to 40d; builds on
  work-plane-align-screen-bookmarks. `viewport/align_to_screen.rs`.
- An app setting (Units preferences), never in the scene.
- Shapes, Solid Sketch and tool centres keep the automatic plane; not
  measured: `docs/questions/work-plane-align-to-screen.md`.
- Tests: `align_to_screen_tests.rs`. Not checked by hand on a Mac.
