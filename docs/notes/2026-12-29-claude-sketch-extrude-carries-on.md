## What's new

- **Sketch Extrude** carries on: draw a second stroke and it grows from the
  end of the first, instead of replacing it. Each stroke is its own undo step.

## Build log

- Sketch Extrude strokes chain (#2908, branch
  claude/sketch-extrude-carries-on): a press with a stroke drawn runs
  `Continue` first (`viewport/sketch_pen.rs` `keep_sketch_stroke`), so the new
  stroke starts from the end caps. A stroke that ended on a refused point
  keeps the last good shape shown. Tests: `sketch_extrude_stroke_tests.rs`,
  `sketch_extrude_clean_spec.rs`. Not hand-checked.
