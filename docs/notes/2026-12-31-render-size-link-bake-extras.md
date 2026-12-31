## What's new

- **Frame Width** and **Frame Height** of the Render item can be linked. Click the chain button to keep their proportion, so going from Full HD to 4K takes one number.
- Right-click a bake item and choose **Duplicate** to copy it with all its settings.
- A bake item's **File Name** can hold `<mesh>`, `<map>` and `<file>`: the mesh and UV map baked into, and the scene's name.

## Build log

- #1479: the UIC-56/57 link on the Render item's frame size. `render/frame_size_link.rs` spreads an edit, `form/rows.rs` `linked_number_d` is a form number row with room for the link button. An edit starts from the size before the last linked one, so rounding to whole pixels doesn't add up. A camera's Resolution Override has no link.
- #2272: `operandi.bake.item.duplicate`. No Copy and Paste: a bake item's lists hold ids of its own scene's meshes and outputs.
- #2305: `render/bake_items/files.rs`. Our own addition, not measured behaviour. Several meshes share one picture, so `<mesh>` is the first one's name and the number of others. A scene doesn't know its file, so `bake_files` takes the scene's name from the app.
- Not hand-checked.
