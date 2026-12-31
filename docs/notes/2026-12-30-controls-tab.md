## What's new

- **Command regions**, in the new **Controls** tab of the Setup set: make a patch of a mesh a button that selects an item and runs a command. Point at it in Items mode and it lights up; click it and the control you need is ready.

## Build log

- Controls tab (Jason, 2026-12-30: "lets get those going"), from CONTROLS.md
  (CTL-01..19). Core `scene_items/command_regions.rs`: which polygons are in a
  region is kept with the polygon sets, so mesh edits carry it; what it does is
  in `ItemCommon::command_regions`. Scene feature `command_regions`.
- App: `items/controls_tab.rs` (fields, Assign window, switches),
  `viewport/command_region_view.rs` (click on press, highlight),
  `toolbox.setup.controls.json`. The commands have the reference's names.
- A region runs only tools, view changes and commands Undo takes back, checked
  when it is set and again on the click: a scene can come from anyone.
- Ours: a plain tint without stripes; a handle or an item's own drawing in front
  of the region is clicked first; the rest in `docs/questions/controls-tab.md`.
- Tests: `tests/command_regions.rs`, `controls_tab_tests.rs`,
  `command_region_view_tests.rs`.
