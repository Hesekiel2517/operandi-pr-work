## What's new

- A kit's panel opens over the main window the first time, not on another
  screen. Choosing a panel that is already open brings it to the front.
- Other floating windows also open over the main window the first time, and
  come back there if the screen they were on is gone.

## Build log

- Floating window places (a tester's report, 2026-12-29; UIC-73, UIC-183,
  UIC-189; branch kit-panels-over-main). `window_layout/window_state.rs`
  `floating_place` picks the place, `floating.rs` `opening_place` asks it for
  every floating window, Render and Preview included. `floating.rs`
  `WindowPlace` moves a window that Windows opened on a screen with another
  scale. `palettes.rs` `toggle_palette`: a kit panel is brought forward, not
  closed. Tests: `a_floating_window_first_opens_over_the_main_window_on_its_screen`,
  `a_place_keeps_its_physical_pixels_on_a_screen_with_another_scale`,
  `a_new_window_opens_over_the_main_one`,
  `asking_for_an_open_kit_panel_brings_it_forward`. Not checked on Windows,
  or with two screens at different scales.
