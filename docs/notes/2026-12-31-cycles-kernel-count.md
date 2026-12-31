## What's new

- On a Mac, the first **Cycles** start in the viewport now counts the render kernels as they load, so you can see how far it is.

## Build log

- Cycles' Metal device already says "12 / 80 render kernels loaded" while it waits. The bridge now
  passes Cycles' status text on (`report_live_progress`), `live.rs` `kernels_loaded` reads the count
  and `cycles_view.rs` `preparing_text` shows it. Other systems' kernels ship ready-made, so there is
  nothing to count there. Tests: `the_feed_counts_loaded_kernels_until_cycles_moves_on`,
  `cycles_view_counts_kernels_while_it_waits`.
- **Rerun `scripts/build-cycles.sh`** (ABI 57; 56 belongs to the open branch cycles-view-reuse-light).
- By hand on a Mac: `live_start_on_a_mac_counts_kernels` (ignored) prints the counts of a real start.
  Measured on an M1 Max with a new app identity and an empty Cycles cache (busy machine, so rough):
  4 of 80 after 0.8 s, 72 after 19 s, 79 after 54 s, picture finished after 107 s. The last kernels
  are the slow ones, so the note says so from 75 on.
- Preview (F8) and the Render window (F9) don't count yet.
