## What's new

- **Python Expression**, a new rig modifier: wire channels into it and a
  short Python script works out one channel from them, frame by frame.
  It can look back at earlier frames and keep values from one frame to
  the next, so a channel can spring, lag or settle behind keyed motion.
  Add it in the Schematic (Add > Script > Python Expression) and write
  its script with **Edit Script...**.

## Build log

- `mod.python` (`rigging/rig_python.rs`): wired inputs `in.<name>`, one
  output, `run(inputs)` with `scene_time`, `frame`, `fps`, `remap()`, and
  the Python Mesh Op's `history` / `state` (shared `history_window.rs` /
  `frame_state.rs`, its own state store). Runs on the Python Mesh Op's
  thread, sandbox and approval token; an unapproved or failing script
  leaves its channel alone and says why (`rig_python::outcome`). Inside
  another step's look back (`Rig::looking_back`) it runs with now alone
  and keeps no state. Commands `operandi.rig.pythonAdd` / `pythonSet`
  (never approve), bridge `pyexpress_list` / `pyexpress_set`. Idea from
  pyMop's PyExpress (MIT, DEPENDENCIES.md). Tests: core `rig_python.rs`
  (4), python `expression_tests.rs` (5), app `schematic_python_ui_tests.rs`
  (1). Not hand-checked: docs/PYTHON_EXPRESSION_GUI_QA.md. Not yet:
  several outputs on one piece, mesh inputs, a Properties panel, presets.
