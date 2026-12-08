# `layouts/`: layout files and the dock tree (app)

A layout is a named arrangement of the whole main window, kept as data.
The main code is the owner file `../layouts.rs` (loading, saving and
switching layouts, `layout.restore`); this folder holds `dock.rs` (dock
tree persistence and the projection for the stock columns).

- Shipped layouts: `assets/layouts/*.json`.
- The layout model itself (splits, tab groups, windows) is the
  [`operandi-layout`](../../../operandi-layout/README.md) crate.
- Editing layouts, palettes, workbenches and forms is in
  [`window_layout/`](../window_layout/README.md).
- See [WORKSPACE_LAYOUT.md](../../../../docs/WORKSPACE_LAYOUT.md).
