## What's new

- Opening a new scene or a file no longer turns off the **falloff** in the
  scene you came from. It's there again when you go back.

## Build log

- A new or opened scene still starts with no falloff, and a falloff picked
  there still follows you between scenes. The scene left behind keeps its own
  in `History::falloff_left` (`editor/falloff_history.rs`), and takes it back
  when it returns with none on. Also covers a scene whose saved Curve falloff
  replaced the other scene's. Tests: `scenes_tests.rs`
  `a_new_scene_leaves_the_falloff_on_in_the_first_one` and the two after it.
  Not hand-checked. Action Center and Symmetry are not covered.
