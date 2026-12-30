## What's new

- **Window > Frame Time** has a speed bar: green when the view draws fast,
  then yellow, orange and red as it slows down.

## Build log

- A kit author's request, passed on by the maintainer 2026-12-30 (branch
  frame-time-colors). `graphics/frame_stats.rs`: `speed_color` (green from 50
  fps, yellow from 30, orange from 15), `lit_blocks` (6 fps a block, 10
  blocks). The limits and the look are our own, not measured anywhere. The
  numbers keep the text color; the bar uses the theme's Item Editor Colors.
  Test: `the_speed_bar_goes_from_red_to_green`.
