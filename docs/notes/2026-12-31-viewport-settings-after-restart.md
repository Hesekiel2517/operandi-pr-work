## What's new

- **Viewport Properties** you change are still there after you close Operandi and open it again. Each viewport still starts in **Performance**, or in your own **Default for 3D Viewport**, so a heavy scene never opens straight into a slow view.

## Build log

- GitHub #3054. Layouts always saved these settings, but `start_views_on_new_look` replaced every view with a fresh one at launch (the 2026-12-20 rule about heavy scenes). It now starts the preset fresh and puts the user's changes back: `ViewDisplay::at_launch` in `view/preset_switch.rs`, on the same rules as a preset switch. Changes made on top of a saved default stay too. A view saved by an older build with other built-in defaults can bring those older values back once; **Reset to** clears them. Tests: `changed_settings_survive_a_restart` and the two after it in `preset_switch_tests.rs`. Not hand-checked.
