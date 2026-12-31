# Statistics panel on a mesh with a Mesh Stack

- **STM-Q01 (open).** Which geometry does the panel count while a
  component mode selects on a stack's result (MSS-30/31): the Base Mesh,
  the full result, or the result at the picked row? Until it's measured
  it counts the Base Mesh, as before (`scene_items/statistics.rs`
  `snapshot`, 2026-12-30).
- **STM-Q02 (open).** What do **+** and **−** select there, and does the
  **Sel** column count picks made on the result? Until it's measured both
  work on the Base Mesh's own selection (`scene_items/statistics_edit.rs`
  `select`, 2026-12-30). Asked for with GitHub #47.
