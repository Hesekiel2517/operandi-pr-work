## What's new

- A kit can put its own settings on every light, or any other kind of item, in **Properties**. They are saved with the scene and can be keyed.

## Build log

- Kit Properties rows with `create = true` show the kit's default and add a user channel (RG-53) on the first change, as one undo step; `color` is a kind for these rows. `kits/kit_channel_rows.rs`, app `kits/kit_channel_row_ui.rs`. Lights carry `user_channels` in the render snapshot and `operandi.scene.snapshot`, and changing one refreshes the live view and the preview (`render/preview.rs`). Tests: `every_kind_makes_a_channel_that_holds_it`, `a_keyed_channel_reads_at_the_current_frame`, `a_row_that_makes_its_channel_is_checked`, `a_row_can_make_the_channel_it_needs`, `a_light_s_user_channels_refresh_the_picture`. Checked in a macOS build with a renderer kit: rows on lights, a drag, undo, redo, save and reopen, the live view and a final render.
