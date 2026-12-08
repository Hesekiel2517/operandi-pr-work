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
- `canvas.rs`: `show`, the one call a level makes each frame. It turns
  egui input into a `PointerFrame`, steps the gesture and draws.
- `gesture.rs`: the pointer and key handling as a pure state machine
  (`CanvasState`, one per canvas). What a drag does is decided when it
  starts: the level's navigation, then middle or secondary pan, then (in
  `Interaction::Edit`) the port's `PortDrag` rule or moving a movable
  box, else pan.
- `events.rs`: what the canvas reports (`CanvasEvent`). The canvas
  changes only its view; moves, wiring, deleting and menus are the
  level's, done with its existing commands.
- `paint.rs`: drawing.

## Gotchas

- Every `MoveStarted` gets exactly one `MoveEnded`, and every wire drag
  one `WireDropped`, finished or cancelled. A cancelled move means "put
  the box back at `from`".
- egui keeps a drag while its widget is missing for some frames, and
  ends one as "stopped" both on release and on its own Escape. The canvas
  treats a stopped drag as letting go, as today's editors do. A drag that
  stopped while the canvas wasn't drawn is cancelled as `LostCapture` the
  next time it is. A level that hides the canvas mid-drag can also call
  `CanvasState::cancel`.
- Escape cancels (instead of dropping) only with `escape_cancels`, which
  no editor turns on yet (a behaviour change waiting for the maintainer).

## Testing

`view_tests.rs`, `geometry_tests.rs`, `nav_tests.rs`, `gesture_tests.rs`
(gestures frame by frame without egui) and `canvas_tests.rs` (real egui
input, and drawing odd models).
