# `node_canvas/`: the shared node canvas (app)

One canvas for every box-and-wire editor: the rig Schematic, the material
Node View board and the Node Material graph will all draw through it
([ONE_SCHEMATIC_HANDOFF.md](../../../../docs/ONE_SCHEMATIC_HANDOFF.md)).
It knows nothing about rigs or materials. A level (an editor) builds a
`CanvasModel` from scene data each frame, keeps its own `CanvasView`s,
selection, style and navigation, and turns what the canvas reports into
its existing commands.

This area is the base: it uses only egui. `nodes/` and `rigging/` use it,
never the other way round. Until the editors move onto it (handoff steps
2-4) nothing in the app calls it; its `mod` line in `main.rs` carries an
`expect(dead_code)` that fails the build once it is no longer needed.

## Start here

- `model.rs`: boxes, ports, wires and stubs, in page units.
- `view.rs`: pan and zoom (`CanvasView`), page-to-screen `Transform`,
  zoom about a point, Fit.
- `geometry.rs`: screen positions, wire curves and hit tests (`Hits`,
  with port over stub over box over wire).
- `style.rs`: the numbers a canvas is tuned by. Each editor's preset lives
  with that editor, not here.
- `nav.rs`: the `CanvasNav` trait a level passes in, and `SimpleNav`.

## Testing

`view_tests.rs`, `geometry_tests.rs`, `nav_tests.rs`.
