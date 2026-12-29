## What's new

- **Render settings hold keys.** Every number, switch, choice and colour on
  the Render item, Final Color's Denoising, and Bloom and Glare has a status
  light: click it to key the value. Right-click for Copy, Paste and Reset.
- **Render passes** can carry render settings, so one scene can hold a draft
  and a final quality, or a pass per renderer.
- **Cmd+V** over the Render item's rows, or a shader layer's, pastes onto
  that row's owner. It used to go to the selected item.
- A row with keys shows its red light again where the row knew its own
  default, for example on physics items.
- The Graph Editor shows the curves of picked Render item and shader layer
  channels, and the timeline names their owner instead of showing a number.

## Build log

- #2886, part of #41. `render/render_channels.rs` holds the table; the Render
  item is layer 0, as its user channels already were. App rows name their
  channel through `render/render_rows.rs`.
- Curves are held inside each setting's range when they pose. Reset restores
  a new scene's value. Auto Key All keys an edited setting.
- Not built: keys on Renderer and Dicing Camera (not numbers), channel links
  and node ports for layers and the Render item, the Channels list for both.
- Tests: core `tests/render_channels.rs`, app `render/render_rows_tests.rs`.
