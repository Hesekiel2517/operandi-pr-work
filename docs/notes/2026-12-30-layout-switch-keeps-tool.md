## What's new

- Cube, Bevel, Edge Bevel and Loop Slice stay on when you switch layouts, and
  you go on with the same shape.
- Opening the Paint layout no longer drops the tool you have on, or loses a
  half-drawn Pen polygon.

## Build log

- LSW-20 to LSW-27 (layout fix 6, 2026-12-30; branch
  layout-switch-keeps-tool). `restore_layout` refused every live tool but the
  transform ones; the four tools measured since stay on too
  (`stays_on_across_a_switch`). Tools nobody measured behave as before
  (LSW-Q2, LSW-Q3, docs/questions/layout-switch-tools.md).
- The Paint layout started Paintbrush when it opened, which dropped a
  transform tool or a Pen polygon. It leaves a tool that is on alone now.
- LSW-27: a layout whose open command changes the selection mode acts like
  the same change by hand; there is no rule for layouts only. Known
  difference: our mode change keeps the result but drops the tool, where the
  reference keeps it on (LSW-26, LSW-Q1). No shipped layout changes the mode
  today.
- Tests: `layout_tool_tests.rs` tries every tool that starts on a small mesh.
