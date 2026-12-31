## What's new

- **See what a live renderer is doing.** Turn on **Live Renderer Progress** in
  **Preferences > Display > 3D Information Overlays**, and a view drawn by
  Cycles, Storm or another live renderer says at its lower right how far the
  picture is, for example **Cycles: 9 of 16 samples · 2 s**, then
  **Finished** and how long it took.

## Build log

- `render/live_progress.rs` words the line (`Overlays::live_renderer_progress`,
  off, provisional). A kit's renderer passes its `status:` text on; Cycles
  gives its sample count. **Finished** is said only of a converged picture of
  the last view and scene sent (`caught_up` in `storm_pose.rs`). While the line
  is shown and the picture isn't finished, the view keeps looking for the
  renderer's news four times a second; otherwise it rests as before. Tests:
  `live_progress.rs`, `the_progress_line_says_finished_only_of_the_view_as_it_is_now`,
  and the Cycles view's `cycles_view_restarts_the_session_for_each_pose_and_keeps_the_last_picture`.
