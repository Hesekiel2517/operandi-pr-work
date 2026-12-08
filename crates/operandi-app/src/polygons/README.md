# `polygons/`: polygon tools UI (app)

Panels, dialogs and app routing for the Polygon and Edit tabs: Bevel,
Extrude, Smooth Shift and Thicken, Spike, Subdivide (and Tab
subdivision), Reduction, Mesh Cleanup, Set Part, Unify, Detriangulate,
Flip It, Relax Mesh and the dialogs of the tools that came from Taz'
kits. Geometry is in core's [`polygons/`](../../../operandi-core/src/polygons/README.md).

## Start here

- `edit_panel.rs`: the Edit tab, a form (`assets/forms/toolbox.edit.json`).
- `subdivide_ui.rs`: the Subdivide group and Center.
- `bevel_panel.rs`, `smooth_shift_panel.rs`, `spike_panel.rs`,
  `reduction_panel.rs`: tool panels.
- `*_dialog.rs`: dialogs on the shared form dialog (UIC-80..99).

## Testing

One `*_tests.rs` per tool, mostly checking the routes (panel row,
command, shortcut) since core tests the geometry: `polygon_*_tests.rs`,
`subdivide_tab_tests.rs`, `subdivision_tests.rs`,
`extrude_numeric_panel_live_tests.rs`, `twist_bevel_tests.rs`.
`drop_lag_tests.rs` is an opt-in speed probe.

## Gotchas

- Panels hold presentation only. Geometry and the tool lifecycle stay in
  core, so the command line and MCP get the same behaviour.
