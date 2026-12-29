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
- Together with several drags in one total (FSD): the reset fits to the points
  the first drag began at and keeps the total. After a total has ended
  (FSD-20) the mesh stays and the falloff is fitted to it as it is now.
  Tests: `fsd_resetting_*` in `ctrl_constrain_tests.rs`.
- `the_falloff_menu_weight_map_choice_picks_a_map` failed now and then: kit
  falloffs from tests beside it moved the menu's rows. Those tests now take
  turns (`menu_turn`).
