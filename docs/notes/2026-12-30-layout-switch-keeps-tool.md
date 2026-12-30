## What's new

- You can switch layouts with a tool on. The tool stays on, with what you
  dragged so far, and a half-drawn Pen polygon goes on where you left it.

## Build log

- LSW-20 to LSW-22, LSW-64 (layout fix 6, 2026-12-30; branch
  layout-switch-keeps-tool). `restore_layout` refused for every tool but the
  transform ones; now only for a kit's own tool, which is tied to the view it
  started in (LSW-Q2, docs/questions/layout-switch-tools.md).
- The Paint layout started Paintbrush when it opened, which dropped the tool
  that was on. It leaves a tool on now.
- A layout whose open command changes the selection mode finishes the Pen
  polygon first. No shipped layout has one today.
- Tests: `layout_tool_tests.rs` tries every tool through every shipped
  layout.
