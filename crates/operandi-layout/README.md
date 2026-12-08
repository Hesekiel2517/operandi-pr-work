# operandi-layout

The workspace layout model: the main window's tree of panes in splits and
tab groups, plus panes torn off into their own windows. Panes are named
(`Pane`), never tied to the widgets that draw them, so moving or docking
a pane changes only where it is drawn. Layouts save and load as versioned
JSON, separate from scene files.

- `src/lib.rs`: the model. Splitting, tabbing and drag-and-drop come from
  `egui_tiles`; a torn-off pane is an egui native viewport (its own OS
  window).
- `src/window.rs`: saved window layouts.
- `src/edge_dock.rs`: viewport zones (Left/Right/Lower Viewport) around
  the view area.
- `examples/`: a small standalone demo.
- Used by the app's [`layouts/`](../operandi-app/src/layouts/README.md)
  and [`window_layout/`](../operandi-app/src/window_layout/README.md).
- See [WORKSPACE_LAYOUT.md](../../docs/WORKSPACE_LAYOUT.md).
- Gotcha: the JSON is versioned. Users keep layout files across updates,
  so a format change needs a version step and a reader for the old one.
