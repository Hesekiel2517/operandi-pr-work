# Macros: recording and running

Asked of research on 2026-12-30 (SPEC-MACRO-GAPS v3).

- **MGP-Q01 (open).** What does recording do when it starts or stops with a
  tool open? Until it's measured the open tool is dropped first, so the
  recording replays from its first line (`macro_run.rs`,
  `drop_tool_before_macro`).
- **MGP-Q02 (answered, MGP-30..39).** A click in the view is recorded as a
  line that doesn't say what was hit, and that line fails on replay. Ours
  records the elements by number instead (`macro_selection.rs`).
- **MGP-Q03 (answered, MGP-20..27).** `select.element`
  (`select_element.rs`). Its third number, which picks one side of a UV seam,
  is accepted and does nothing yet.
- **MGP-Q04 (open).** Running a macro with a tool open: ours drops the tool,
  as its own undo step.
- **MGP-Q05 (open).** Storing under a name that is taken: ours refuses.
- **MGP-Q06 (answered, MGP-45, MGP-46, MGP-49).** An Action Center or falloff
  chosen from the menu is recorded there without saying which one, and its
  replay fails. Ours records the choice.
