## What's new

- **Mirror, Array, the clone tools, the slice tools (except Pen Slice), Symmetrize, Pen, Arc, Tube, UV
  Project, UV Unwrap, Radial Sweep, Curve Extrude and Sketch Extrude** now run while a falloff is on. They used to refuse to
  start. They ignore the falloff and leave it on for your next tool. While one is
  open the falloff's settings are grey and say **This tool ignores falloff**.

## Build log

- Tools that ignore a falloff (FET-01, FET-02, FET-20, FO-17; Greg, Discord
  2026-12-29, branch falloff-ignored, on top of falloff-every-tool).
  `Tool::ignores_falloff` is the list, `Editor::open_tool_ignores_falloff` the
  question the views and panels ask, `Editor::falloff_weights` the one place
  such a tool would have picked the falloff up.
- Tests: `tests/every_tool_falloff.rs` runs each of them with and without two
  falloffs and compares the meshes; `falloff_stack_tests.rs` has the grey section.
- Not built: Bridge follows a falloff (FET-10), Poly Haul (FET-17), edge and
  vertex weights (FET-14). Not measured: FO-Q19 in
  `docs/questions/falloff-stack.md`.
