## Build log

- The two Cycles selected-fill tests (`render/cycles_view/selection_fill_tests.rs`)
  failed on fast machines: the view draws no fill for `SETTLE` (120 ms) after
  the camera moves, and their five frames could all be drawn sooner. They now
  move the time of the last change back by `SETTLE` instead of depending on
  how long a frame takes. Test only; the app is unchanged. On the
  Mac each test passed 80 of 80 runs (before: 6 and 26 of 80).
