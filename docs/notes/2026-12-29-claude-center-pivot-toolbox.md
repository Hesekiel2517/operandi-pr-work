## What's new

- Hold **Space** in **Center** or **Pivot** mode and the **Dynamic Toolbox**
  is no longer empty: it moves the center or pivot to the **Middle**, **Top**,
  **Bottom**, **Left**, **Right**, **Front** or **Back** of the bounding box,
  or matches it to another item.

## Build log

- Center and Pivot groups in the Dynamic Toolbox (#2905, the maintainer picked
  "Build it" 2026-12-29, branch claude/center-pivot-toolbox): forms
  `toolbox.center` and `toolbox.pivot`, two more mode groups in
  `form_editor_dynamic.rs`, and **Center** / **Pivot** buttons for a form's
  **In Mode**. The commands are the ones Edit > Center to Bounding Box runs.
  A Dynamic Toolbox someone already edited keeps its own list until
  **Revert**. Tests: `center_pivot_toolbox_tests.rs`. Not hand-checked.
