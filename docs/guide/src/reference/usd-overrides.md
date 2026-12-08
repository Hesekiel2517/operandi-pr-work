<!-- help-ids: usd.exportOverrides ; template: concept ; since: 0.1.0 -->
# USD override layers

When your scene came from USD files, **File > Export USD Overrides Only…** saves only what you changed, as a small USD layer that sits on top of the original files. Opened in another USD program, the layer shows the scene as you edited it, and the original files are never touched. That fits a pipeline where the set, the props and the layout belong to other people and you hand back only your changes.

## Export the overrides

1. Import a USD file (**File > Import…** or **File > Open…**), and make your changes.
2. Choose **File > Export USD Overrides Only…**.
3. Pick where to save the layer. Next to the original file is a good place: the layer then finds it by a relative path.

The status bar says what was written, for example *Wrote overrides: 2 moved, 1 deleted*, and lists anything it couldn't write.

An unchanged scene writes a layer with no changes in it.

## What goes in the layer

| You changed | The layer holds |
|---|---|
| An item's position, rotation or scale | Its new transform |
| Whether an item is hidden | Its visibility |
| A mesh's points (same polygons) | The new point positions |
| A mesh's material, to one the file already uses | A binding to that material |
| A deleted item | Its prim, switched off (deactivated), so it stays in the file but doesn't show |
| A new mesh or Group Locator | The whole item |
| A new Reference item linking a USD file | A reference to that file |

The layer keeps the original file's units and up axis, so its numbers read the way the file's do.

## What isn't written

These are listed in the status bar instead:

- **New polygons** on an imported mesh (added, removed or rebuilt). Use **File > Export USD Overrides, Meshes in Full…** to write those meshes whole: their points and polygons replace the file's, and the file's UVs, normals and creases for them are switched off, because they no longer fit.
- **Renames** and **a new parent** for an imported item: USD finds a prim by its name and place, so the layer can't say it moved.
- **A material the file doesn't use**, on an imported or new mesh.
- **New cameras, lights** and other new kinds of items.
- An item whose transform is animated in the file loses that animation where you moved it: the layer holds where it is now.

Items are compared with what a fresh import of the original file gives, with the file's own units and up axis. If you imported with other units or another up axis, export the overrides from a fresh import instead.

## Commands

| Command | What it does |
|---|---|
| `usd.exportOverrides filename:<file>` | Writes the override layer. Without a filename, opens the file panel. |
| `usd.exportOverrides full:true` | Also writes imported meshes whose polygons changed in full. |

## Related

- [Reference items](reference-items.md)
