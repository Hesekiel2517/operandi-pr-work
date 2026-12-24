<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Kit commands

Kit API 2 (`api_version = 2`) lets a kit add commands. Each command is a
list of command lines Operandi already runs, so it needs no helper
program. The fields are listed in the
[manifest reference](manifest.md#command); this page says how the
commands behave. The second half lists the `operandi.kit.*` commands that
manage kits.

```toml
[[command]]
name = "bevelKit.insetFlip"          # required, see "Names"
help = "Insets the selected polygons, then flips them."   # required, one line
example = "bevelKit.insetFlip inset:0.05"                 # optional
undo = true                          # optional, default true: one undo step
run = ["poly.bevel inset:{inset}", "poly.flip"]           # required

[[command.arg]]                      # optional, in order (positional order too)
name = "inset"
type = "distance"                    # text integer float percent distance angle boolean choice
default = "0.1"                      # optional; no default = required
label = "Inset"                      # optional, shown in help
# choices = ["a", "b"]               # only for type = "choice"
```

Put `run` (and every other key of the command) **before** its
`[[command.arg]]` tables: in TOML, a key after a table header belongs to
that table, so a `run` below an argument is read as the argument's field
and refused as unknown.

`examples/kits/command_macro` is a kit with two commands and no helper,
and `examples/kits/tri_import` (the [tutorial](getting-started.md)) mixes
a command with an importer.

## Where a kit command works

Once the kit is on, the command works everywhere a built-in one does:

- typed on the command line;
- in menus, pies and toolbars (a form control naming the command);
- in key maps;
- from Python, `operandi.run("bevelKit.insetFlip", inset="5mm")`;
- over the MCP bridge's `command_run`, when every line it runs has a
  headless form (see below).

`help <name>` and `command.list` show it, marked with the kit's name.
Turning the kit off removes its commands at once; a menu, pie or toolbar
entry naming one shows as missing (red, UIC-221) rather than vanishing.

## How a command runs

- **run** is a list of command lines, run in order. `{argname}` becomes
  the argument's value as typed, in braces when it holds spaces
  (`{Road Sign}`). `{{` and `}}` are literal braces. Each line must start
  with a command name, not an argument, and every `{name}` must be one of
  the command's arguments.
- **Arguments** are given by name (`inset:0.05`) or by position, in the
  order the `[[command.arg]]` tables list them. A value is checked against
  its type before any line runs:

  | Type | Accepts |
  |---|---|
  | `text` | anything |
  | `integer` | a whole number |
  | `float` | a number |
  | `percent` | a number, with or without `%` (`50%`) |
  | `distance` | a number, with or without a unit (`10cm`, `2mm`) |
  | `angle` | a number, with or without a unit (`30deg`) |
  | `boolean` | `true`/`false`, `on`/`off`, `yes`/`no`, `1`/`0` |
  | `choice` | one of `choices`, in any case |

  A missing argument with no default is refused: "`<name>`: Missing
  required argument `<arg>`". An argument the command doesn't have is
  refused too.
- A line that fails stops the rest and the **whole command is undone**;
  its message is the command's error.
- **undo = true** (the default): the lines make one undo step named after
  the command. Use `undo = false` only for commands whose lines change
  nothing undoable (they only select, show or report).
- A command given a `?` value is a **query**, whether the caller passes
  it as a bare word (`mykit.thing ?`) or by name (`value:?`). Queries are
  allowed only when `run` is a single line (a multi-line command is
  refused with "can't answer ?"); the answer is that line's answer
  (`run = ["item.channel intensity {value}"]` with `value:?`). An
  argument whose default is `?` makes the bare command a query, so it
  needs a single line too.
- A kit command may call **another command of the same kit**. One that
  calls itself, directly or through others, is refused when the kit
  loads, naming the chain (`a.x calls itself: a.x → a.y → a.x`).
- **Headless**: the MCP bridge (`command_run`) and headless Python run a
  kit command only when every line names a command with a headless form
  (or another such kit command). Otherwise the command "needs the running
  app". Commands that start interactive tools (`tool.set ...`) are the
  usual reason.
- **Units without the window**: the app's typed lines read units for
  arguments that take a distance or an angle. Headless lines read plain
  numbers only (metres, degrees, fractions), so a headless run of
  `mykit.x size:10cm` fails with "`dist` must be a number". Give
  defaults in plain numbers, and tell script writers to do the same.

Which command lines exist, with their arguments, is in `help`,
`command.list`, and [COMMAND_REGISTRY.md](https://github.com/operandi3d/operandi/blob/main/docs/COMMAND_REGISTRY.md).

## Run a function of the kit

In an API 4 kit with a Python program ([`[runtime]`](api4-contract.md)), a
command can name a function instead of command lines:

```toml
[[command]]
name = "pairKit.add"
help = "Adds pairs of meshes."
label = "Add Pairs"
callback = "add_pairs"

[[command.arg]]
name = "count"
type = "integer"
default = "1"
```

```python
import operandi

def add_pairs(count):
    for _ in range(count):
        operandi.run("mesh.new")
        operandi.run("mesh.new")
    return count * 2
```

- The function gets every argument by name, as a plain Python value: a
  number, `True` or `False`, or text. A `distance` arrives in metres, an
  `angle` in degrees and a `percent` as a fraction (`50%` is `0.5`). A
  number typed without a unit is taken as metres or degrees. A `choice`
  arrives spelled as the kit spells it.
- `effect` says what the command does: `edit` (the default) changes the
  scene, `ui` changes only the interface, `side_effect` acts outside
  Operandi, and `query` changes nothing and answers.
- Typed, or picked from a menu, the command waits for its turn like the
  kit's other work, and Operandi stays usable. It is one undo step named by
  `label`. The answer of a `query` shows on the status line.
- `operandi.run("pairKit.add", count=2)` in a script waits for the function
  and gets what it returned: text, numbers, `True`, `False`, `None`, lists
  or dicts. It is part of that script's undo step.
- A function that fails keeps what it changed before the error, as a script
  does. Undo takes that back.
- The command greys while the kit's program isn't running, and says why.
- It needs the running app for now.
- A kit's function can't call another function command of the same kit. Call
  the Python function itself.
- Another command of the kit may run it, but only as its single `run` line.

## Names

Kit API 2 commands are named freely, not only after the kit's id
(`mcpBridge.start` is fine):

- A name is `space.rest`: letters, digits and `_` in `space`, starting
  with a letter; `rest` any non-empty mix of letters, digits, `_` and `.`.
- `space` may be anything **except** Operandi's own namespaces: the first
  part of every built-in dotted name (`poly`, `item`, `scene` ...) plus
  `operandi`, `app`, `kit`, `plugin`, `cmds` and `command`. The refusal
  names the namespace. The kit's own id is always allowed, and is the
  safest choice.
- The name can't be an old spelling of a built-in command.
- Names compare ignoring case, like every other command.
- If two kits that are on claim the same name, the first by folder name
  keeps it; the other kit loads without that command, and
  `operandi.kit.list` reports "`<name>` is already `<other kit>`'s
  command".

## Managing kits: the operandi.kit commands

There is no Kits window yet: kits are managed with these commands, typed
or from a script. None of them is undoable.

| Command | Arguments | Does |
|---|---|---|
| `operandi.kit.list` | none | Each kit in the Kits folder: id, version, on or off, the file types and commands it adds (and any another kit has), or why it can't load. |
| `operandi.kit.install` | `path:` a `.opkit` package, `.zip` or kit folder; `replace:true` to install over the same kit | Copies the kit into the Kits folder, **left off**. Without `replace:true`, an installed kit with the same id is refused. With no path it is **System > Install Kit…**: choose a package, then the install dialog. |
| `operandi.kit.enable` | `id:` | Turns a kit on (the user's "I trust this kit" step). Its file types join File > Import and its commands are registered at once. |
| `operandi.kit.disable` | `id:` | Turns it off. Its file types and commands go at once; scenes that used it still open. |
| `operandi.kit.remove` | `id:` | Turns the kit off, deletes its folder from the Kits folder and forgets it in `kits.toml`. |
| `operandi.kit.manager` | none | Shows or hides the Kit Manager (**System > Kits…**). |
| `operandi.kit.panelSet`, `operandi.kit.panelGet` | `panel:` `key:` `value:` | Set and read a kit panel's values ([Kit menus and panels](ui.md)). |
| `operandi.kit.reload` | none | Reads the Kits folder again, after you change an installed kit by hand. |
| `operandi.kit.openFolder` | none | Shows the Kits folder in the file browser, making it if needed. |
| `operandi.kit.check` | `path:` a folder or `.zip`; `format:json` | The port report of a kit written for the reference app, read without running anything. See [porting](porting.md). |

- The **Kits** folder is inside Operandi's data folder; QA builds use
  their own (`OPERANDI_DEV_DATA`). Which kits are on is kept in
  `kits.toml` in the data folder, next to the Kits folder. For an API 4
  kit it keeps [the files you approved](api4-contract.md#try-the-echo-worker).
- Values with spaces go in braces: `path:{/Users/me/My Kits/tri_import}`.
- Over the MCP bridge, `operandi.kit.check` also runs headless through
  `command_run` (it's a query that needs no window).

## Follow scene changes from a render bridge

Use `operandi.scene_snapshot(transforms=True)` in Python or run
`operandi.scene.snapshot transforms:true` to read the document's camera,
lights and mesh transforms during a move. This mode always reads the
current document and ignores `time`, `geometry`, `matrices` and `lxo`.
For a bridge that follows the 3D view, `operandi.view_camera()` also includes the `camera` item ID
while you look through a scene camera. Its eye follows the view during
navigation.

To check Instancer changes, call `operandi.scene_snapshot(matrices="none")`
or run `operandi.scene.snapshot matrices:none`. Each scatter still gives its
`count` and `revision`. When a scatter's revision changes, pass its
`<instancer>|<source>` ID to `matrices` to retrieve its world matrices.
The default snapshot includes the matrices for every scatter.

## Read every vertex map from a scene snapshot

A bridge whose renderer reads more than one UV map, or weight and colour
maps, asks for them with the meshes' geometry. Call
`operandi.scene_snapshot(geometry="all", maps="all")` in Python, or run
`operandi.scene.snapshot geometry:all maps:all`. To get only some maps,
pass their names instead of `"all"`, for example
`maps=["Texture", "Dirt"]` or `maps:Texture,Dirt`.

Each mesh named in `geometry` then has a `maps` list, in the order the
Vertex Maps list shows the mesh's maps. Each entry has:

- `name` and `kind`: `uv`, `weight` or `color`.
- `domain`: `point` gives one value per entry of `points`; `corner` gives
  one value per polygon corner, in the order of `polygons`.
- `values`: a UV is `[u, v]`, a weight is a number and a colour is linear
  `[r, g, b, a]` (an RGB map has alpha 1). `null` means that point or
  corner has no value, which is not the same as 0.
- `selected` (UV maps only): `true` for the mesh's current UV map.

The values follow the surface the snapshot sends. On a subdivided mesh
every map comes per corner of the subdivided polygons. UV maps are
smoothed as the render smooths them, and weight and colour maps are
blended across each polygon as renders blend them. A corner that blends
in a corner without a value is `null`.

Morph, normal and other map kinds aren't sent yet. Each map that is left
out is listed in the mesh's `notes` with its `name`, `kind` and the
`reason`. Without `maps`, the answer is the same as before, and `uvs`
still carries the first UV map as it always has.

Large meshes give large answers, so ask for maps only when a mesh's
`revision` changed.

## Save into the user's project

Call `operandi.project_paths()` in Python, or run
`operandi.project.paths`, to find where the active project keeps things.
It answers `None` (`null`) without a project; otherwise the project's
`name`, `root` and `folders`, such as `folders["renders"]` and
`folders["cache"]`, as full paths. Save renders and caches there when a
project is set, so they land next to the user's other files. It only
reads: a kit can't change the project.

`operandi.scene_file()` (`operandi.scene.file`) tells where the open scene
is saved: its `path` and `name`, both `None` before its first save, and
`modified`, True when it has unsaved changes. Name what the kit writes
after the scene with it, such as `chair.usdc` for `chair_v003.opscene`.

## Read the environment from a scene snapshot

Call `operandi.scene_snapshot()` in Python or run `operandi.scene.snapshot`.
The `environment` field describes the top visible environment. An image
environment gives you its image path and intensity. A material environment
gives you the gradient colours, `sky_exponent` and `ground_exponent`.

For daylight, `sun_light` is the scene item ID of the assigned sun, or
`null` if you have not assigned one. Read `sun` for the direction toward
the sun. The material also supplies `haze`, `disc_size` (1 means 100%),
`disc_color`, `disc_in_scatter`, `sky_gamma`, `clamp_sky_brightness`
and `ground_albedo`. With all environments hidden, `environment` is `null`.

## Read lights from a scene snapshot

Call `operandi.scene_snapshot()` in Python or run `operandi.scene.snapshot`.
`lights` lists every light that renders. Each light gives its `kind`,
`world` rows (it shines down its local −Z), `intensity` (already dimmed by
Dissolve), `color`, `shadows`, `visible_to_camera` and its raw sizes and
angles (`radius`, `width`, `height`, `length`, `spread_angle`,
`cone_angle`, `soft_edge` in degrees, `ellipse`).

The full snapshot also gives what a [render snapshot](ors.md#lights)
says about the light, under the same names and with the same values:

| Key | Meaning |
|---|---|
| `intensity_unit` | `W/m2` (directional), `W/sr` (point, spot, photometric) or `W/sr/m2` (area, portal, cylinder, mesh, dome). |
| `dissolve` | How much Dissolve dims it (0..1). |
| `size`, `shape` | Area and portal: `[width, height]` in metres with the item's scale applied, and `rectangle` or `ellipse`. |
| `falloff` | Point, spot, area: `inverse_square`, `linear` or `none`. |
| `visibility` | `camera`, `diffuse`, `specular`, `reflection`, `refraction`. |
| `light_group` | The light's own pass name (LPE Label), if it has one. |
| `links` | Light linking, if it is on: `mode` (`include` or `exclude`) and `items` (item IDs). |
| `mesh`, `use_mesh_transform` | Mesh light: the item ID of the mesh that glows, or `null` without one, and whether the glow stays where that mesh is (otherwise the light's transform places the mesh's shape). A render draws that mesh as the light, not as itself: send the mesh or the light, not both. |
| `radiance` | Dome light: the even light it adds from every direction, linear RGB (colour × intensity, with Dissolve and the light material's opacity applied). |

A key a light kind doesn't use is left out. `intensity` keeps its old
meaning: the light material's opacity is not in it (a render snapshot's
`intensity` has it). `transforms:true` answers stay as small as before and
don't carry these keys.
