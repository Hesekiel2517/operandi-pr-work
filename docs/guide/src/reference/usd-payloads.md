<!-- help-ids: usd.payload ; template: concept ; since: 0.1.0 -->
# USD payloads

Big USD scenes keep their heavy parts in **payloads**: a building's furniture, a city block, a character's high-detail mesh. A payload can be left unloaded, so the scene opens fast and you load only the parts you are working on.

## Open a file with payloads unloaded

In the **Import USD** options that show when you open a USD file, turn off **Load Payloads**. Every payload in the file stays unloaded. Each one shows in the Items list as a group, and in the 3D view as a dashed box where its contents would be.

## Load or unload a payload

1. Select an item that came from the USD file.
2. In **Properties**, under the line that says which file it came from, a payload's item says whether it is loaded, with a **Load Payload** or **Unload Payload** button.
3. Click the button.

Loading reads the payload's contents from the file again. Unloading takes them out of the scene and leaves the dashed box. Each is one undo step for each file.

With several items selected, every selected payload loads or unloads at once.

What stays the same:

- The payload's own item keeps its name, place and visibility.
- Items you made yourself under it stay, moved to the top of the Items list.

What doesn't: edits you made to the payload's contents go when you unload it.

## Saving and exporting

The scene saves which payloads are unloaded, so they stay unloaded when you open it again. **File > Export USD Overrides Only…** doesn't treat an unloaded payload as deleted. USD files don't record what's loaded, so another USD program loads it as usual.

A scene with an unloaded payload saves as a version older builds of Operandi can't open.

## Good to know *(provisional)*

- A full **USD** export writes the geometry you see, so an unloaded payload is left out of it.
- Loading and unloading read the file with the built-in USD reader, so a large file takes a moment.
- The dashed box comes from the file's own size hint for the payload. When it has none, the box is 1 m across.

## Commands

| Command | What it does |
|---|---|
| `usd.payload` | Loads the payloads of the selected items. |
| `usd.payload load:false` | Unloads them. |
| `usd.payload all:true` | Loads every payload in the scene (`load:false` unloads them all). |
| `operandi.usd.import payloads:false` | Opens a USD file with its payloads unloaded. |

## Related

- [USD variants](usd-variants.md)
- [USD override layers](usd-overrides.md)
- [Reference items](reference-items.md)
