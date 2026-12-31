## What's new

- With **Local**, the **Transform** tool's rings now lie the way it turns vertices, edges and polygons. They were drawn along the polygon's own axes, but dragging one turned it about the world's.

## Build log

- GitHub #2281. AFS-01 and AFS-12 already had Transform's rotation right (the same world axes as Rotate); only its rings were drawn and dragged on the arrows' axes. `Resolved::ring_axes` (`pivot_service.rs`) is the turn of the group under the handle, for both tools; `ring_axis`, `ring_frame`, `ring_turn_sign` and `ring_drag_turn` (`viewport/handles.rs`) read it. No edit's result changes. Tests: `view/transform_ring_axes_tests.rs`. Not hand-checked.
