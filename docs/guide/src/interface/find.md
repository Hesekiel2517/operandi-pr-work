<!-- help-ids: find ; template: concept ; since: 0.1.0 -->
# Find

**Find** looks for commands, items and materials by name, in one window at the
pointer. Press **Cmd+F** (**Ctrl+F** on Windows and Linux) and type a few
letters of the name.

It stays open until you pick something, press Esc, press the key again or
click outside it. Moving the pointer away doesn't close it.

## What it lists

The sections always come in the same order. A section with no match is left
out.

1. **Commands**: what works in the selection mode you are in. A greyed row
   says why it can't run now.
2. **Convert To Edges**, **Convert To Vertices** and **Convert To Polygons**:
   commands for the other component modes. See below.
3. **Scene**: the scene's items, hidden and locked ones too. They are marked
   **Hidden** or **Locked**, and finding one doesn't change that.
4. **Materials**: the materials in the Shader Tree.
5. **Commands in other modes**: in Items mode, commands that need a component
   mode, with the mode to switch to.

You can type words in any order, and part of a type or a tab's name counts
too: `light key` finds a light named "Key". Before you type, Find offers the
commands you picked last and the ones on your mode's own tab.

## Pick a row

Click it, or move with the Up and Down arrows and press Enter.

| You pick | What happens |
| --- | --- |
| A command | It runs, the same as its button. |
| An item | It is selected and shown in the Items list. The view stays. |
| An item, with Shift+Enter, Shift+click or its **Frame** button | The view also moves to it. |
| A material | It is selected and shown in the Shader Tree. |

Tab switches between **All**, **Commands** and **Scene**; Shift+Tab goes back.

## Convert To

With polygons selected, type `bevel` and you get **Edge Bevel** too, under
**Convert To Edges**. Picking it bevels the edges around your polygons.

The header says what your selection turns into before you click, such as
"8 edges, the outline":

- **Polygons to edges** gives the outline of the selected polygons. A
  selection with no outline, such as a whole closed mesh, gives every edge.
- **Polygons or edges to vertices** gives all their points.
- **Vertices to edges** gives the edges with both ends selected.
- **To polygons** gives only polygons whose points or edges are all selected.
  If there are none, the rows are greyed.

Your own selection and mode stay as they were, or come back when the
command's window or tool closes. The exception is going up to polygons: you
end in Polygons mode, with those polygons selected.

## Good to know

- Over the Graph Editor, the same key fits the graph to its keys instead.
- To change the key, look for **Find** in the
  [Input Map](input-map.md).

## Related

- [Items list](../panels/items-list.md)
- [The tool bar](tool-bar.md)
