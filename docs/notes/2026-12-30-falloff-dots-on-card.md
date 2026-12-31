## What's new

- A **falloff**'s dots in a wireframe view and its **Show Edge** lines now show on
  a mesh of any size. They used to stop at 20,000 points.

## Build log

- From 1,000 marks up, the graphics card draws the dots and lines from three lists:
  the points, their weights and the edges (`viewport/falloff_marks_gpu.rs`). Turning
  the view sends nothing; a changed falloff sends only the weights. Fewer marks are
  still painted as shapes, and so are up to 20,000 where there is no graphics card.
- The view's notes about left-out dots and lines are gone; the one for meshes over
  67 million points stays. Tests: `falloff_marks_gpu_tests.rs` compares the pictures
  with the shapes'.
