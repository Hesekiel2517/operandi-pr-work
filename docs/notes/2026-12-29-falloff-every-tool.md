## What's new

- **A second falloff has its own handles** in the 3D and UV views, and its own
  **Draw in View** button. Before, only the first falloff showed any.
- **Falloff > Add** fits a **Radial** or **Cylinder** to your selection, so its
  handles appear around it.
- **Spike** takes a falloff while it is open, before or after you spike. Adding,
  changing or dragging one reshapes the spikes you just made, in the same undo
  step. **Ellipsoid**, **Torus** and **Capsule** take one while open too.
- The **Falloff** menu is grey, and says why, whenever the open tool doesn't use
  one. It used to offer a choice that then failed with Bridge, Polygon Reduction,
  Arc, Tube, Text and Teapot.

## Build log

- Falloffs with a tool open (Greg, Discord 2026-12-29, branch
  falloff-every-tool). `editor/dispatch_routes.rs` refused falloff commands for
  the tools with a session of their own; `Editor::open_tool_takes_falloff` is
  now the one answer the menu, the pie and the handles ask.
  `Editor::reshape_live_spike` (FO-14, UIC-78, TWF-25);
  `falloff_history.rs` joins the edit to the live Spike step.
- Handles (TWF-01..03, TWF-10): `viewport/falloff_view.rs` `falloff_layers` and
  `falloff_handle_layer`, `uv_view/uv_falloff.rs` `UvFalloffGrip`.
- Tests: `tests/every_tool_falloff.rs` opens every tool and picks, stacks and
  clears a falloff; a new tool must be added to its table to compile.
  `deformers/falloff_stack_tests.rs`, `uv_second_falloff_drags_by_its_own_handles`.
- Not built: the tools that refuse a falloff but should run and ignore it
  (FET-01/02), Bridge (FET-10). Open questions: `docs/questions/falloff-stack.md`.
