## What's new

- Moving the view inside the **Preview** now moves the camera it looks through, so the **Preview** and your camera always match. **Undo** puts the camera back.

## Build log

- RP-Q8 answered by Jason (2026-12-31), as Preview spec 2.3 says: navigation in the picture moves the chosen camera like a Camera view. Before, it made a private view that silently stopped following the camera until the camera was picked again. `render/preview_navigation.rs`, tests in `preview_navigation_tests.rs`. Not hand-checked.
- An edit made after `poll_preview` in a frame with no input after it (a Camera view wheel zoom, written on a timer) now asks for the frame that shows it (it could lag by about half a second): `wake_preview_for_edits`.
