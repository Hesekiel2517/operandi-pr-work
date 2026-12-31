## What's new

- Working on a lower row of a **Mesh Stack** with **Hide** on is fast again: while you drag, only the steps you can see run. The hidden ones catch up when you let go.

## Build log

- GitHub #3080. Every change ran the whole stack before the view got the lower row's mesh. `mesh_stack/shown_step.rs` now runs the steps up to the shown row by themselves; the full run starts from that result, after the drag. The app says each frame which row is shown (`Editor::sync_shown_step`).
- The hidden steps still run in a drag when another stack links the mesh or an instance shows it. Other readers in the viewport (a Replicator's prototype, physics) catch up at the mouse-up. Renders, exports and Freeze ask for the current result, as before.
- Cube with seven Subdivide steps above it (98,304 polygons), debug build on a cloud machine, per change until the picked row shows: 1,233 ms before, 6 ms after. The hidden steps' own cost is unchanged.
- Tests: `tests/shown_step.rs`. Not hand-checked, and not tried with the reporter's scene.
