## What's new

- Opening the Paint layout no longer drops the tool you have on, or loses a
  half-drawn Pen polygon.

## Build log

- LSW-20 to LSW-22 (layout fix 6, 2026-12-30; branch
  layout-switch-keeps-tool). The Paint layout started Paintbrush when it
  opened, which dropped a transform tool or a Pen polygon. It leaves a tool
  that is on alone now.
- Transform tools and Pen already stayed on through the other layouts; tests
  now hold that. Every other tool still asks to be dropped before a switch,
  as before: only those two were measured (LSW-Q3,
  docs/questions/layout-switch-tools.md).
- Known difference from LSW-22: a layout whose open command changes the
  selection mode finishes the Pen polygon, as measured, but also drops Pen
  (LSW-Q1). No shipped layout has such a command today.
- Tests: `layout_tool_tests.rs` tries every tool that starts on a small mesh.
