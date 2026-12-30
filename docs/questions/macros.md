# Macros: recording and running

Asked of research on 2026-12-30 (SPEC-MACRO-GAPS v0, section 2).

- **MGP-Q01 (open).** What does recording do when it starts or stops with a
  tool open? Until it's measured the open tool is dropped first, so the
  recording replays from its first line (`macro_run.rs`,
  `drop_tool_before_macro`).
- **MGP-Q02 (open).** Which lines come out for clicks, lassos, mode changes
  and item picks? Until then they aren't recorded, and stopping says so
  (`macro_recorder.rs`, `note_missed`).
- **MGP-Q03 (open).** Picking by number: the layer's number, where counting
  starts, edges, a number that doesn't exist. No `select.element` until then.
- **MGP-Q04 (open).** Running a macro with a tool open: ours drops the tool,
  as its own undo step.
- **MGP-Q05 (open).** Storing under a name that is taken: ours refuses.
- **MGP-Q06 (open).** Does Automatic record any interface command? Ours
  records none, but does record an Action Center, falloff or Symmetry chosen
  meanwhile, since the replay needs it.
