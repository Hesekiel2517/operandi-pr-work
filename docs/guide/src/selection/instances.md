<!-- help-ids: Select Source of Instance, Select Instances, select.itemSourceSelected, select.itemInstances, select.itemSource ; template: concept ; since: 0.1.0 -->
# Select source and instances

A **Mesh Instance** shows another mesh item's mesh, so editing either one changes both. Two entries in the **Item Operations** menu (the right-click menu in **Items** mode) jump between an instance and its source.

## Select Source of Instance

Replaces each selected instance with its source.

- Several instances of one source give that source once.
- Selected items that aren't instances stay selected, and come first in the selection.
- It is greyed out until at least one selected item is an instance.
- Making an instance of an instance links the new one straight to the original, so there are no chains: every instance points at the one source.

## Select Instances

Replaces the selection with every instance of the selected sources, in the order the instances were made. If you select several sources, each source's instances come in turn.

- The sources themselves, and any other selected items, are dropped from the selection.
- It is greyed out until a selected item has instances. An instance on its own does not reach its siblings: select its source first (**Select Source of Instance**), then **Select Instances**.

Both work with a component mode on (**Vertices**, **Edges** or **Polygons**). They change the item selection and leave the mode as it was.

## Commands

| Command | What it does |
|---|---|
| `select.itemSourceSelected` | **Select Source of Instance** on the selection |
| `select.itemInstances [item:id] [mode:add]` | **Select Instances**; with `item`, that source's instances; `mode:add` keeps the current selection |
| `select.itemSource item:id [mode:add]` | the source of one named instance; `mode:add` keeps the current selection |

## Related

- [Selection modes](selection-modes.md)
- [Duplicate Mode](../duplicate/duplicate-mode.md): how instances are made
