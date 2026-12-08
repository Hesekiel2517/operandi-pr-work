<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# Importers and helper protocol 1

An importer kit (API 1) adds file types to **File > Import** and to
drag-and-drop. Operandi never loads the kit's code into itself: the kit
ships a **helper program**, Operandi runs it once per import, and the
helper converts the user's file into a format Operandi reads itself. That
keeps a crashing or slow helper from taking Operandi down, and lets the
helper use any language and any licence.

The fields are in the [manifest reference](manifest.md#importer). The
examples are [`examples/kits/off_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/off_import)
(a Rust helper, no dependencies) and
[`examples/kits/tri_import`](https://github.com/operandi3d/operandi/tree/main/examples/kits/tri_import) (a Python
script, built in the [tutorial](getting-started.md)). The code is
`crates/operandi-core/src/kits/kit_import.rs`.

## Helper protocol 1

For each import Operandi runs:

```
<helper> import <input file> <output file>
```

- **Environment.** The working folder is the kit's folder.
  `OPERANDI_KIT_PROTOCOL=1`, `OPERANDI_KIT_DIR=<kit folder>` and
  `OPERANDI_KIT_OPTIONS=<file>` are set. The options file is JSON with
  the import's option values (see [Import options](#import-options)); it
  is `{}` for an importer without options.
  Check the protocol and exit with an error if it isn't one you know; a
  later protocol may add new first words besides `import`.
- **Input.** `<input file>` is an absolute path to the user's file. Read
  it; never change it.
- **Output.** `<output file>` is in a new, empty scratch folder, ends in
  the manifest's `output` extension, and is named after the input
  (Operandi names the imported items from it). You may write other files
  next to it (a glTF's `.bin` and textures); the whole folder is deleted
  afterwards.
- **Success.** Write the scene to `<output file>` and exit 0. Operandi
  reads it with its own reader, so what comes in is exactly what that
  reader takes from the format.
- **Notes for the user.** Print lines starting `note:` on stdout
  (`note: 3 faces could not be meshed`). They're shown with the import's
  other notes, the leading `note:` removed. Other stdout lines are
  ignored, so you can leave debug output there.
- **Progress.** While you work, print `progress: <fraction> <stage>` on
  stdout and flush it (`progress: 0.4 Meshing: 6 of 14 parts`). The
  fraction runs from 0 to 1 (values outside are clamped); the stage is
  shown under the bar. A helper that prints none gets a moving bar with
  no fraction. Older Operandi builds ignore these lines.
- **Errors.** Print a plain message on stderr and exit non-zero. The user
  sees the last few non-empty stderr lines, so make the last one say what
  went wrong, in words a user understands (`line 3: expected 9 numbers,
  found 8`, not a stack trace alone).
- **Failure cases.** A helper that crashes, exits non-zero, writes no
  file, or runs past `timeout_seconds` fails the import, and is stopped
  if it's still running. Operandi and the open scene are untouched.
- **Stdin is closed.** Never wait for input or show a window.
- **Cancel.** The helper runs as the leader of its own process group.
  Cancel (and the timeout) send SIGTERM to the whole group, then SIGKILL
  two seconds later, so worker processes you start go too. On Windows
  the helper is killed. Nothing you wrote is read.
- **Stay in your lane.** Don't touch any file except the output folder,
  and don't reach the network.

File > Import (the menu, the file panel) runs the helper off the main
thread behind a progress window: bar, stage, seconds and **Cancel** (Esc).
Operandi stays drawn; the scene changes only when the import finishes,
as one undo step. `scene.importReference` from scripts and the MCP bridge
waits for the helper instead, so its items are there when the line
returns. Keep the timeout realistic for big files.

## Import options

An importer may declare values the Import dialog asks for before the
helper runs, with the kinds `distance`, `angle`, `percent`, `number`,
`count`, `choice`, `check` and `text`:

```toml
[[importer.option]]
key = "subd"                 # letters, digits, _; the JSON key
label = "SubD"               # Title Case, no colon (UIC-86)
kind = "check"
default = false              # the kind's own default when left out
hint = "A Catmull-Clark cage, creased on hard edges."   # the tooltip
# count: min, max (default 0..1000); choice: choices = ["A", "B"]
```

- Values arrive in `OPERANDI_KIT_OPTIONS` in Operandi's units: distances
  in metres, angles in radians, percentages as fractions (0.5), counts as
  whole numbers, choices as the index, checks as true/false. The dialog
  shows them in the user's units.
- Operandi keeps each importer's last OK'd values per user, in the dialog
  memory (`dialog-values.json` in Operandi's data folder) under the key
  `kit:<kit id>:<importer label>`. Every key starting `kit:<kit id>:`
  belongs to that kit, and this format stays stable
  (`forget_kit_import_options` in `operandi-app/src/files/kit_import_ui.rs`
  removes them). Changing the label starts it over; a remembered value
  that no longer fits its option is dropped.
- Scripts give them as JSON: `scene.importReference filename:part.step
  options:{"subd":true}`. Keys left out take their defaults; an unknown key
  or a value that doesn't fit is refused before the helper runs.
- An importer without options imports straight away. Older Operandi
  builds refuse a manifest with `[[importer.option]]` (unknown fields are
  errors), so put `api_version = 2` on a kit that uses them.

## Choosing parts

An importer whose file holds an assembly can let the person pick parts
before anything is imported. Put `structure = true` on the `[[importer]]`
table; the helper then answers a second verb:

```text
<helper> structure <input file> <output.json>
```

with the same environment and options file as `import`. It should be
quick (read the tree, don't mesh) and may print `progress:` lines. The
JSON:

```json
{"version": 1, "name": "rig", "nodes": [
  {"id": "a:1", "parent": null, "name": "Leg", "kind": "assembly"},
  {"id": "p:7", "parent": "a:1", "name": "Foot", "kind": "part",
   "copies": 2, "faces": 46}
]}
```

- One node per assembly and per placed part, depth first, a parent
  before its children. `kind` is `assembly` or `part`; `copies` (how
  often the same part is placed, default 1) and `faces` (a rough size,
  default 0) are shown as columns. Other keys are ignored.
- `id` is yours: unique in the file, and the same for the same file in
  `structure` and `import` (don't make it depend on the options).
- File > Import then runs the options dialog, `structure` behind the
  progress window, and shows the tree in the **Import Structure** panel.
  Each row has a check box; an assembly's box turns everything under it
  on or off and shows a dash when its parts differ. Each placed part is
  its own row, so the copies of a repeated part are picked one by one.
- **Import** runs `import` with the option `include`: the ids of the
  checked parts, in file order. It is left out when every part is
  checked. Bring in only those parts; leave out assemblies with nothing
  left in them. `include` is Operandi's key when `structure` is on: an
  `[[importer.option]]` may not use it.
- Scripts: `scene.importReference filename:rig.step
  options:{"include":["p:7"]}` imports the same way without the panel.
- To let the person choose, name a `check` or `choice` option with
  `structure_option = "<key>"` next to `structure = true`. The panel then
  opens only when that check is on or that choice is past its first
  entry. With the check off or the first choice selected, **OK** imports
  the whole file straight away. Both helper calls receive the option
  values you confirmed. Omitting `structure_option` keeps part picking
  on for every import with `structure = true`.

## Choosing the output format

`output` must be a format that carries its own units and axes:

| Output | Good for |
|---|---|
| `glb` / `gltf` | Most importers: metres, Y up, meshes, hierarchy, UVs, basic materials. The best default. |
| `ply` | Plain meshes (points and polygons), the simplest to write by hand. |
| `fbx` | Hierarchies with transforms, when your source library already writes FBX. |
| `usd` / `usda` / `usdc` / `usdz` | Rich scenes, when your library writes USD. |

OBJ and STL aren't allowed: they carry no units, so Operandi would scale
them by the user's File I/O preferences and the same file would import
at different sizes on different machines.

## Writing a helper

**Any language works**: the helper is just a program. Some choices:

- **Rust, C or C++**, compiled per platform. Fast, no runtime for the user
  to install. `off_import` shows a Rust helper in its own Cargo workspace
  (so it doesn't build with Operandi), and a `build-kit.sh` that puts the
  binary where `kit.toml` expects it (`bin/<os>-<arch>/`).
- **Python or another script** with `any` as the platform: quick to write,
  but the user needs the interpreter, and Windows can't run `#!` scripts.
- **A library you wrap**, such as OpenCascade for STEP: ship its shared
  libraries next to the helper and its licence texts with the kit.

Tips:

- Test the helper on its own first, the way Operandi runs it:
  `OPERANDI_KIT_PROTOCOL=1 ./helper import in.ext /tmp/out.glb`.
- Make errors specific (which line, which entity) and put the reason last.
- Write points in metres. If the source format has units, convert; if it
  has none, say in a `note:` what you assumed.
- Large files: stream rather than load everything, and print one
  summary `note:` at the end rather than a line per item.
- Don't print `note:` lines for every warning; sum them up
  (`note: 12 faces skipped (fewer than 3 points)`).

## How kit file types fit in

- A kit adds new extensions only. It can't take over a type Operandi reads
  itself (`obj`, `fbx`, `usd`, `lxo`, `opscene` ...); the manifest is
  refused with ".ext files are read by Operandi itself".
- If two kits that are on claim the same extension, the kit whose folder
  comes first by name keeps it, and the other is reported ("is already
  imported by another kit").
- Turning a kit off removes its file types from **File > Import** at
  once.

## Testing an importer

- Unit-test the helper on its own (`off_import` has `cargo test` tests in
  `helper/`).
- In a QA build, install the kit, turn it on, and import a few real
  files, including a broken one and a big one.
- In Operandi's tests, `crates/operandi-core/tests/kits.rs` drives a kit
  without the app (`kit_folder::install`, `kit_import::load`,
  `kit_import::run`). Its ignored test `the_example_kit_imports_its_cube`
  packs and installs `off_import` end to end:
  `cargo test --locked --workspace -- kits::the_example_kit --ignored`.
  `kit_commands::the_tutorial_kit_imports_and_welds` does the same for
  the tutorial kit.
