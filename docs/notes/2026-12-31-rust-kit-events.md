## What's new

- **Compiled kits can have tools that react to clicks.** A tool written in
  Rust, C or C++ can hear every press, drag, release and key, as Python ones
  do, with one Undo per press. Both example kits have a new tool, **Pin**.
  This is experimental, like all compiled kit tools.

## Build log

- A `[[tool]]` with `events` can now be written in Rust, C or C++. It hears
  the same presses, drags, releases and keys as a Python one and answers the
  same way, with one Undo per press.
- C: `op_tool_event_<name>` with `OpToolEventCall`, and `op_tool_step` to
  write the answer (`operandi_kit_v4.h`). The event is a table, the answer is
  JSON, and the tool's state is plain bytes that Operandi keeps.
- Rust: `export!(events: name)`, with `Event`, `Answer`, `Plan` and `Mark`.
  The state is any type serde can write.
- The interface is still experimental. This only adds to it, so
  `OP_MESH_EVALUATE_REVISION` stays 1 and kits built before keep working.
- Both example kits (`native_demo`, `rust_demo`) have a third tool, Pin.
- Not included: calling Operandi's own tools, such as Bevel, from a kit.
