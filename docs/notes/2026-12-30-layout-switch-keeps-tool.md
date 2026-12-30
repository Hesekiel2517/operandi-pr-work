## What's new

- You can switch layouts with any tool on. It stays on, and you go on with the
  same shape.
- Opening the Paint layout no longer drops the tool you have on, or loses a
  half-drawn Pen polygon.

## Build log

- LSW-20 to LSW-33, LSW-64 (layout fix 6, 2026-12-30; branch
  layout-switch-keeps-tool). `restore_layout` refused every live tool but the
  transform ones; it refuses none now, a kit's own tool included. A switch in
  the middle of a drag still waits.
- The Paint layout started Paintbrush when it opened, which dropped a
  transform tool or a Pen polygon. It leaves a tool that is on alone now.
- LSW-27: a layout whose open command changes the selection mode acts like
  the same change by hand; there is no rule for layouts only. Known
  difference: our mode change keeps the result but drops the tool, where the
  reference keeps it on (LSW-26). No shipped layout changes the mode today.
- Open points: docs/questions/layout-switch-tools.md.
- Tests: `layout_tool_tests.rs` tries every tool that starts on a small mesh;
  `kit_event_tool_tests.rs` a kit's own.
