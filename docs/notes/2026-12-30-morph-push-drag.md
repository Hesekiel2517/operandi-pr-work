## What's new

- **Morph Push** can be dragged: click **Drag in View** in its menu, then drag right in the view to push the morph out, left to pull it in.

## Build log

- Morph Push in the view (Jason, 2026-12-30: "lets get those going"), from
  MORPH-PUSH.md (MCG-12, MCG-13): app `items/morph_push_tool.rs`, a utility tool
  like Retopo Sketch, on with the command `Morph Push`. A drag shows the push
  live and runs one `morph.push` when it is let go, so it is one undo step.
- Ours: a pixel counts for the size it has at the middle of the mesh, as in our
  other distance drags; a second drag goes on from the shown Distance; a typed
  Distance pushes by the difference; the switches count from the next drag.
- Tests: `items/morph_push_tool_tests.rs`.
