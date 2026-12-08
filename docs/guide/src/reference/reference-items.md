<!-- help-ids: reference.add reference.reload reference.makeLocal ; template: concept ; since: 0.1.0 -->
# Reference items

A **Reference** item links a file into your scene instead of copying it. Its contents show in the viewport and in renders, but the scene saves only the file's path, so a set or prop used in many shots stays one file on disk, and every shot picks up its changes.

It works best with USD files (`.usd`, `.usda`, `.usdc`, `.usdz`). Operandi scenes and the model files **Import…** reads can be referenced too.

## Add a reference

1. Choose **File > Reference…** (or **Item > Add Reference…**).
2. Pick the file.

A new item named after the file appears, selected, with the file's contents under it. It is one undo step.

Move, rotate, scale, hide and parent the Reference item like any other: everything it shows comes along. A click on anything it shows selects the Reference item itself.

## What you can and can't do

The referenced contents are read-only. They don't show in the **Items** list, and you can't select their polygons, edges or points. That keeps the link honest: the file is the one place they change.

To edit them, select the Reference item and click **Make Local** in its Properties. The contents become ordinary items under it, with their materials, and the link is gone. **Make Local** is one undo step, so **Undo** brings the link back.

If you'd rather have a copy from the start, use **File > Import…** instead.

## When the file changes

Operandi reads a referenced file once and keeps what it read. When the file changes on disk, the status bar says so, and the Reference item's Properties show **The file changed on disk. Reload to see it.**

Click **Reload** to read it again. With Reference items selected, **Reload** reads their files; with none selected, `reference.reload` reads every referenced file. Reload isn't an undo step, because your scene itself doesn't change.

## When the file is missing

A scene whose referenced file has moved or gone still opens. The Reference item stays where it was, shows nothing, and its Properties say **Missing**. Put the file back (or move it to where the item expects it) and click **Reload**.

Inside a project, referenced files in the project folder are saved relative to it, like pictures, so a project you copy or move keeps finding them. Files outside a project are saved with their full path.

## Good to know

- Environments in a referenced file are left out: your scene keeps its own.
- The referenced file's materials aren't added to your Shading panel. Its polygons use a material of the same name in your scene if there is one, else the default. **Make Local** brings the file's materials in.
- **File > Export ▸ USD** writes a Reference item that links a USD file as a USD reference to that file, not a copy, so the exported scene stays small and follows the file too. A file below the exported file's folder is referenced by a relative path. Other exports, and references to files that aren't USD, write what the Reference item shows as ordinary geometry.
- A scene with a Reference item saves as a version older builds of Operandi can't open.

## Commands

| Command | What it does |
|---|---|
| `reference.add filename:<file>` | Adds a Reference item linking the file. Without a filename, opens the file panel. |
| `reference.reload` | Reads the selected Reference items' files again, or every one's when none is selected. |
| `reference.makeLocal` | Turns the selected Reference item's contents into ordinary items. |

## Related

- [Opening LXO scenes](lxo-scenes.md)
- [VDB Volumes](vdb-volumes.md)
