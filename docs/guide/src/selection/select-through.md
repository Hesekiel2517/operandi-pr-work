<!-- help-ids: Select Through ; template: concept ; since: 0.1.0 -->
# Select Through

**Select Through** lets you pick something new while **Move**, **Rotate**,
**Scale** or **Transform** is on, without dropping the tool first.

## Turning it on

Tick **Select Through** in **Preferences > Input > Selection**, or run
the **Select Through** command (give it a key in **Edit > Input Map…**). It is
off until you turn it on, and it stays as you left it.

## What a press does

With Select Through on and a transform tool on:

| You press on | What happens |
|---|---|
| a handle | the handle drags, as always |
| an item (**Items** mode), or a point, edge or polygon (**Vertices**, **Edges**, **Polygons**) that isn't selected | it becomes the selection, and the same drag moves it |
| something already selected | the drag moves the whole selection |
| empty space | the drag moves the selection; the selection stays |

The step you made before picking something new is kept, as if you had
dropped the tool. Picking and moving are separate undo steps.

Presses with **Shift**, **Ctrl** or **Alt** keep their usual tool jobs (for
example **Shift** continues the last move).

## Related

- [Selection modes](selection-modes.md)
