<!-- help-ids: Duplicate Mode ; template: tool ; since: 0.1.0 -->
# Drag out copies (Duplicate Mode)

**Control**+**Shift**+drag with **Move**, **Rotate**, **Scale** or
**Transform** copies the selected items and moves the copies; the originals
stay where they are. Drag a handle to move the copies along it, or drag
anywhere else in the view to move them as a plain drag would.

## How to use

1. Switch to **Items** mode and select one or more items.
2. Press **W** (or pick **Move**, **Rotate**, **Scale** or **Transform**).
3. In **Tool Properties**, set **Duplicate Mode** to **Duplicate** or
   **Instance**.
4. Hold **Control**+**Shift** and drag a handle, or anywhere in the view.

The copies are selected when you let go, so the next drag keeps moving
them. Making the copies and dragging them are two undo steps: **Undo** once
puts the copies back where they started, twice removes them.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Duplicate Mode** | **Duplicate** makes ordinary copies of every selected item. **Instance** makes a Mesh Instance of every selected mesh item: it shares the original's mesh, so editing either changes both. Items that can't be instanced, such as locators, are copied. | Duplicate |

The setting is the same for all four tools and is remembered until you quit.

## Tips

- In **Polygon** mode, **Control**+**Shift**+drag copies the selected
  polygons into the same mesh instead, so **Duplicate Mode** is greyed out
  there.
- In **Edge** mode, **Control**+**Shift**+drag with **Move** extrudes the
  selected edges into new polygons and moves the new edges with the
  pointer (as **Edge Extend** does); **Move** comes back when you let go.
- Each copy keeps its original's parent and is named *Name (2)*,
  *Name (3)* and so on.

## Related

- [Duplicate and Duplicate Hierarchy](duplicate-item.md): copies in place
  without dragging
- [Duplicate tab](index.md): copies, instances, Instancers and Transform versions
