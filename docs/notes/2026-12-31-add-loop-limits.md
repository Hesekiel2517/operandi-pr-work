## What's new

- **Add Loop** no longer stops at 1 % and 99 %: **Position** takes any number, like 99.9 % or 0.05 %, and dragging goes all the way to the ends of the edge.

## Build log

- GitHub #3077, measured rules ALL-01..21. Position and Distance 1 have no limits; at exactly 0 or 100 % of the clicked edge there is no loop, but the tool keeps the edge live, so the next value or drag makes it (`LiveCut::AtEnd` in `edge_panel.rs`). With Both Sides the second loop is placed exactly too: it was kept 0.1 % off the first one.
- Changed by it: a click with Absolute Distance on and Distance 1 at 0 makes no loop until you drag or type; it used to make one at 1 %.
- As before: Add Point (1 to 99 %), Split (on the edge only), the `position:` argument of `edge.addLoop` (between 0 and 100 %). Not built: `docs/questions/add-loop-limits.md`.
- Tests: `add_loop_slide_options.rs` (core), `add_loop_slide_options_tests.rs` (app). Not hand-checked.
