## What's new

- A side column or bottom row you fold away stays folded only in that layout.
  Folding the left side in **Model** no longer hides it in **UV**, and
  **Reset Layout** brings folded sides back.

## Build log

- UIC-195, UIC-198 (layout fix 2, 2026-12-30; branch layout-collapsed-sides).
  `WindowLayout::collapsed` and `Live` hold the sides; they were app-wide in
  `layouts.json`. An older state file's sides go to the layout that was open,
  once. Tests: `layout_memory_tests.rs`.
