## What's new

- With a tool on in **Polygons** or **Items**, the pointer over a 3D view is
  four small wedges, turns into the arrow over a handle, and hides while you
  drag.

## Build log

- Tool pointer (MPT-08..10, branch tool-pointer). `viewport/tool_pointer.rs`
  says when, `input_devices/mode_pointer.rs` draws it. Tests:
  `viewport/mode_pointer_tests.rs`. The modes and tools that aren't measured
  keep the arrow (MPT-Q02 in docs/questions/mode-pointers.md). Not
  hand-checked on macOS or Windows.
