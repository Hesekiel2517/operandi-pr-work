# Macros: recording and running

Asked of research on 2026-12-30 (SPEC-MACRO-GAPS v5).

- **MGP-Q01 (answered, MGP-54, MGP-55).** A tool that was already on is
  missing from a recording there, so it can't replay. Ours drops the tool
  first. A tool still on when recording stops gets its `off` line.
- **MGP-Q02 (answered, MGP-30..39).** A click in the view is recorded as a
  line that doesn't say what was hit, and that line fails on replay. Ours
  records the elements by number instead (`macro_selection.rs`).
- **MGP-Q03 (answered, MGP-20..27).** `select.element`
  (`select_element.rs`). Its third number, which picks one side of a UV seam,
  is accepted and does nothing yet.
- **MGP-Q04 (answered, MGP-81).** The open tool's work is fixed as its own
  undo step, the macro is another, and the tool is on again afterwards unless
  the macro used one. Undo then turns that tool off first, as after any tool.
- **MGP-Q05 (answered, MGP-83).** A taken name is accepted there and the older
  macro runs. Ours refuses.
- **MGP-Q06 (answered, MGP-45, MGP-46, MGP-49).** An Action Center or falloff
  chosen from the menu is recorded there without saying which one, and its
  replay fails. Ours records the choice.
- **MGP-Q07 (open).** Which of several selected History rows a macro takes,
  and in what order (MGP-85). There it failed with one row. Ours takes the
  selected rows, oldest first.
