## What's new

- **Image sequences in kits**: a script that loads numbered pictures gets the
  image's id and name back, and can put the sequence on a layer by the path of
  any of its files. Before, the layer got a still of the first frame.
- Image commands accept an image's name, file path or id, and tell a script
  when they fail. `image.list` gives scripts the scene's images.

## Build log

- Reported by a kit author, 2026-12-30 (branch clip-ids-for-kits). One lookup,
  `Scene::image_called`, for every command that takes an image: name, path,
  then our own id (CLN-20..25; the path and the id are our own choice). It is
  used by `texture.setIMap`, `item.channel`, `clip.*`, `operandi.clip.*`,
  `operandi.image.*`, Image Ink and `shader_layer_add`/`_set`.
  `Host::answered` hands a loaded image to `operandi.run`.
  Tests: `a_word_finds_an_image_by_name_then_file_then_id`,
  `a_kit_puts_an_image_sequence_on_a_layer_and_sets_its_speed`.
- Not in it: other app commands that only write a refusal on the status line
  still return True to a script (listed in the pull request).
