<!-- help-ids: operandi.shader.create, operandi.shader.addGroup, operandi.shader.tree ; template: concept ; since: 0.1.0 -->
# Kit materials

A renderer kit (API 3) can add its own kinds of material: materials its
renderer draws and Cycles doesn't know. Once the kit is on:

- `operandi.shader.create <kit id>.<name>` adds one to the Shader Tree, placed
  as Add Layer places a Material: inside the selected Material Group
  (give it with `layer:<id>`), else at the top. A kit usually offers it
  as a Kits menu entry (`[[menu]]` with that command).
- It is a Material layer like any other: Material Groups and their
  masks, Enable, Opacity, order, copy, paste and delete all work as
  usual, and it saves and undoes with the scene.
- Its Properties show Enable, Opacity and one row per value the kit
  declares. Each change is one undo step (a drag is one step), and so
  is `item.channel <key> <value> layer:<id>`; `item.channel <key> ?
  layer:<id>` reads a value.
- Cycles and the 3D view show it as a plain material in the kit's
  **stand-in colour**. The kit's renderer reads its values from the
  scene snapshot (below) and draws the real material.

A scene with kit materials opens without the kit, too. They render as
their stand-in, keep their values, can't be edited, and save back
exactly as they came.

## The `[[material]]` table

```toml
[kit]
id = "studio"
name = "Studio Renderer"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"

[[material]]
name = "paint"
label = "Car Paint"
color = [0.8, 0.1, 0.1]

  [[material.field]]
  key = "flakes"
  label = "Flake Amount"
  kind = "percent"
  default = 0.25

[[menu]]
label = "Add Car Paint"
command = "operandi.shader.create studio.paint"
```

| Field | Type | Required | Notes |
|---|---|---|---|
| `name` | text | yes | Letters and digits, starting lower case; the material type is `<kit id>.<name>`. |
| `label` | text | yes | The new layer's name and its Properties heading. |
| `version` | integer | no | The kind's data version (default 1), saved on each layer. |
| `color` | three numbers | no | The stand-in Diffuse Color Cycles shows, linear RGB 0 to 1 (default mid grey). |
| `[[material.field]]` | tables | no | Its values, as [`[[item.field]]`](items.md), plus the kind `color`: exactly three finite, non-negative linear RGB numbers (`default = [0.8, 0.2, 0.1]`, default 0.8 grey), shown as a colour field and set with `item.channel <key> {0.8 0.2 0.1} layer:<id>`. |

Colour fields keep HDR values above 1. Right-click a swatch and choose **Reset to Default** to restore the kit’s colour. You can undo the reset or each separate drag.

A node graph or anything else larger can live in a `text` value (JSON,
say) that the kit's own panel or view edits.

## In the snapshot

`operandi.scene.snapshot` gives every kit material under `kit_layers`,
by layer id, and each entry of `materials` (by material tag) names the
kit material that shades it, if any, as `kit_layer`: the topmost
enabled one whose Material Groups all match.

```json
"materials": {"Body": {"albedo": [0.8, 0.1, 0.1], "kit_layer": 4294967301}},
"kit_layers": {
  "4294967301": {"name": "Car Paint", "kit": "studio", "kind": "studio.paint",
                 "version": 1, "values": {"flakes": 0.25},
                 "enabled": true, "opacity": 1.0}
}
```

As for kit items, `values` has every value the kind declares, with
defaults for any the layer doesn't have yet.

Material entries can also include `albedo_tex`, `roughness_tex`, `metallic_tex`,
`specular_tex`, `bump_tex` and `normal_tex`, each giving an image path.
For a layered input, the path identifies the first image it uses. The
corresponding `*_osl` shader gives the evaluated input for albedo,
roughness, metallic, specular or bump when available.

`opacity` runs from transparent (0) to opaque (1). A plain opacity image
can supply `opacity_tex`. For a Dissolve image, use `opacity_osl` to
evaluate one minus Dissolve, including any cutouts or masks.

## Finding and adding Material Groups

A kit that turns a scene's materials into its own (say, from a file
another renderer wrote) needs the Material Groups they belong in:

- `operandi.shader.tree` answers every layer as JSON, top row first:
  `layer` (its id), `parent`, `depth`, `name`, `type`, `enable` and
  `library`; a Material Group also its `tag_type` and `tag`, and a kit
  material its `kit` kind. This includes groups derived from an older scene’s
  material tags. Their IDs work on the first edit.
- `operandi.shader.addGroup tag:<name>` adds a Material Group masking that
  polygon tag (`type:` Material, Part or Selection Set; default
  Material), named after the tag and placed as Add Layer places a Group
  relative to `layer:`. If the name is taken, the command adds the first free
  suffix starting at ` (2)`. One undo step.

Then `operandi.shader.create <kit>.<name> layer:<group id>` puts the kit
material inside the group, and `item.channel <key> <value> layer:<id>`
sets its values.

```python
import operandi
rows = operandi.query("operandi.shader.tree")["layers"]
wood = next((r["layer"] for r in rows if r.get("tag") == "Wood"), None)
if wood is None:
    operandi.run("operandi.shader.addGroup", tag="Wood")
```
