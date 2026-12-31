## What's new

- A **falloff**'s shading now works on a mesh of any size and follows your drag,
  because the graphics card works it out. It used to stop at 500,000 points and
  catch up only when you let go. **Soft Selection** and other falloffs that work
  from the selection or the surface still catch up on release on big meshes.

## Build log

- A mesh's corners carry their point's number instead of the falloff's weight, and
  the weights go to the card as a list of their own, one byte a point
  (`graphics/gpu/point_values.rs`). A changed weight used to build and send the
  whole mesh again. Subdivided surfaces keep their polygons' averages, in the
  list's second layer. Weight map colours, UV distortion and selection can move to
  the same list later, one at a time.
- While a giant mesh is built behind the frames, its old picture keeps the weights
  made for it (`Resident::point_values`).
- The points a tool moves and the loose points are kept through a falloff's drag;
  finding them took longer than the weights.
- Dots and Show Edge keep their 20,000 limit. Tests: `point_values_tests.rs`
  compares the pictures with the old way's.
