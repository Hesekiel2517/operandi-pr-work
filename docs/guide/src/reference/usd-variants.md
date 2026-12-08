<!-- help-ids: usd.setVariant ; template: concept ; since: 0.1.0 -->
# USD variants

A USD file can hold several versions of one thing in a **variant set**: a shelf that is *short* or *tall*, a car in *red* or *blue*, a prop at *high* or *low* detail. When you import the file you get each set's default variant. You can switch to another one afterwards without importing again.

## Pick another variant

1. Select an item that came from the USD file.
2. In **Properties**, under the line that says which file it came from, each variant set of its prim, and of the prims above it, has a dropdown named after the set.
3. Pick a variant.

The items standing for that prim, and everything below it, are replaced by what the file holds with the new variant. It is one undo step, so **Undo** brings the old variant back.

What stays the same:

- The item for the prim with the variant set (when it has one) keeps its name, place and visibility. Only what's under it changes.
- Items you made yourself under the old ones stay, moved to the top of the Items list where they were.

What doesn't: edits you made to the replaced items (moved points, new materials, moved children) go with them.

## Saving and exporting

The scene saves your choice. **File > Export USD Overrides Only…** writes it as a variant selection on the prim, so another USD program shows the same variant. (A full **USD** export writes the geometry you see, with no variant sets.)

A scene with a variant you picked saves as a version older builds of Operandi can't open.

## Good to know

- Switching reads the file again with the built-in USD reader, so a large file takes a moment.
- The dropdowns list the sets the file has with its default variants. A set that exists only inside another, non-default variant shows once that variant is picked.

## Commands

| Command | What it does |
|---|---|
| `usd.setVariant set:<set> variant:<name>` | Picks a variant in the set of the selected item's prim, or of the nearest prim above it that has the set. |
| `usd.setVariant set:<set> variant:<name> prim:<path>` | The same, on the set of that prim. |

## Related

- [USD payloads](usd-payloads.md)
- [USD override layers](usd-overrides.md)
- [Reference items](reference-items.md)
