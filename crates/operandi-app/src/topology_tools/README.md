# `topology_tools/`: Topology mode and Topology Pen UI (app)

Topology Mode and the Topology tab (a form,
`assets/forms/toolbox.topology.json`), Topology Pen v2 in the viewport,
and the Tack Tool and Retopo Sketch. Core logic is in
[`curve_tools/topology_pen.rs`](../../../operandi-core/src/curve_tools/README.md).

- `topology_pen_ui.rs`: the pen in the view.
- `topology_mode.rs`, `topology_tab.rs`, `topology_tools_ui.rs`.
- Tests: `topology_pen_ui_tests.rs` (real pointer events),
  `topology_mode_tests.rs`, `topology_tools_ui_tests.rs`.
