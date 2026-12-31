## What's new

- A renderer kit's settings can now be drop-downs, numbers with limits and
  units, and folding sections, with tabs of their own on the **Render**
  item. Rows that don't apply grey out.
- The **Render** item takes the name of the kit renderer you pick, such as
  **Octane Renderer**.
- Tabs that don't fit beside the Properties panel scroll with the wheel.

## Build log

- Doorway 1, part 1 (branch renderer-kit-settings, on top of PR #2851).
  `kits/renderer_setting.rs` holds the setting, its hints (`choices`, `min`,
  `max`, `unit`, `hint`, `tab`, `section`, `enabled_by`) and the values the
  snapshot sends (`sent_settings`); moved out of `kit_render.rs`.
  `render/renderer_settings_ui.rs` draws them; moved out of
  `render_item_ui.rs`. `kit_render::render_item_name` names the item.
- Rows grey out rather than hide (UIC-92, UIC-117). The tab strip scrolls
  (UIC-102). No scene file change: a choice is saved as its value.
- The example kit `snapshot_preview` lists three settings that use them.
  It is now 1.1.0 and asks its helper, so its entry in
  `fixtures/kit-corpus/report.txt` changed; no other kit's did.
- Tests: `kit_renderer_setting_hints.rs` (core),
  `renderer_settings_ui_tests.rs` (app), and the example kit's render test
  (`the_example_kit_renders_a_cube`, by hand).
- Tried in the app on Linux with the example kit, F9 included; not on a Mac. Not built: a renderer without a helper program
  that runs a kit command (part 2, needed for Octane).
