## What's new

- **Reset Falloff** in the **Falloff** menu puts a falloff's settings back to
  their starting values and fits it to your selection again, without touching
  the tool. **Ctrl+D** still resets only the tool.

## Build log

- Reset Falloff (FRS-01..23, the maintainer 2026-12-29, branch falloff-reset).
  `deformers/falloff_reset.rs` works it out, `falloff_reset_ui.rs` has the menu
  entry and the `Reset Falloff [layer]` command. Tests:
  `falloff_reset_tests.rs`. Different from the reference on purpose: Ctrl+D
  leaves the falloff alone, and a reset fits the falloff again. Open:
  FRS-Q01..Q02 in `docs/questions/falloff-reset.md`. Not hand-checked.
