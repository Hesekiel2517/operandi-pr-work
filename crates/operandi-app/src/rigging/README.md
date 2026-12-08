# `rigging/`: rigging UI (app)

The Skeleton tool, the Pose tool, the Bind and influence dialogs, rig
user channels, Auto Rig guides in the view, live muscle wobble, the Rig
tab and the Schematic window. Core is
[`rigging/`](../../../operandi-core/src/rigging/README.md).

- `skeleton_tool_ui.rs`, `pose_tool_ui.rs`: the two drawing tools.
- `schematic_ui.rs`: the Schematic window (F12).
- `character_rig_ui.rs`: Auto Rig in the view.
- `bind_dialog_ui.rs`, `influence_dialog_ui.rs`,
  `rig_user_channels_ui.rs`, `muscle_live_ui.rs`.
- Tests: `skeleton_tool_tests.rs`, `rig_ui_tests.rs`, `rig_tab_tests.rs`
  (every Rig tab button names a command), `items_rig_tests.rs`.
