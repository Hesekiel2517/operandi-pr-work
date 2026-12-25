## What's new

- **Kits can write a modeling tool or a Mesh Stack step in C or C++.** The
  compiled function gets the same whole mesh as a Python one (points,
  polygons, every map, the selection and the falloff) and gives back what
  it changed. The header is new and still under review, so it may change.
  See **Tools in C or C++** in the guide.

## Build log

- Native evaluators (kit platform design 4.4, branch kit-native-evaluators),
  Kit API 4.1. **Draft: the header is not frozen until its review.**
  `operandi_kit_v4.h` gains `OpMeshCall`, the host slots `reserve_result`
  and `explain`, `OP_FAILED` and `OP_VALUE_ITEMS`; the new
  `operandi_mesh_packet.h` has the packet's layout and inline readers and
  writers. A kit exports `op_mesh_evaluate_<name>` for a `[[tool]]
  evaluate` or a `[[meshop]]` with `effect = "mesh"`.
- The kit's process: `operandi-kit-worker/src/native/mesh.rs` (typed
  values, the tool's mesh kept between values, the result buffer);
  `operandi-kit-host/src/child.rs` picks the functions from the manifest.
  `mesh.packet@1` is now offered to native programs too.
- 4.0 kits see no change: the frozen 4.0 fixture still loads
  (`scripts/check-kit-api-native.sh`), and the saved kit report only gains
  the new example.
- Example kit: `examples/kits/native_demo` (Lift and Poke, in C, with
  `package.py`). Compiled on Linux only (gcc and clang, as C11 and C++17).
  Not compiled on a Mac or Windows, not hand-checked in the app.
- Tests: app `tests/kit_worker.rs` `native_mesh`; kit-api
  `tests/kit_api.rs` and `fixtures/kit-api/v1/native_layout.c` (layout).
- Not built: tools with `events`, falloffs, selection steps, item drawings
  and channel drivers in compiled code; a way to stop a running function;
  shared memory pages (packets still travel through the pipe).
