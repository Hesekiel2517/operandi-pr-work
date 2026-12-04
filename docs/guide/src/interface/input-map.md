<!-- help-ids: ; template: concept ; since: 0.1.0 -->
# The Input Map

The **Input Map** is where you change Operandi's keys. Open it from
**Edit > Input Map…**. Every action has a row with its key, and any action
can have more keys besides, each working in its own place.

## One key, different jobs

The same key can do different things depending on where the pointer is,
the selection mode and whether a tool is active. **L** selects a loop in
Vertex, Edge and Polygon mode, adds a Locator in Items mode, and adds a
Locator in any mode while the pointer is over the **Items list**.

When more than one key could run, the most specific one wins:

1. a key for one tool,
2. a key for a panel (over a view, over the **Items list**),
3. a key for some selection modes or tool states,
4. a key that works everywhere.

So a panel's key never fights the app-wide key it shares a letter with:
over that panel it wins, everywhere else the app-wide key runs.

## Change a key

1. Find the action. Type part of its name or a key (**Shift+X**) in the
   search box, or click **Find by Key** and press the key.
2. Click its shortcut and press the new keys. **Esc** cancels.
3. Click **Save Input Map**. Nothing changes until you save.

**Clear** takes the key away; **Reset** puts the factory key back.

## Add another key

1. Click **+** at the end of the action's row.
2. Press the key you want.
3. Choose where it works: **Anywhere**, **Over a 3D or UV view** or
   **Over the Items list**; which selection modes; and whether a tool must
   or mustn't be active. The modes the action can't work in are greyed.
4. Read the lines under the pickers. They say what the key already does
   there, and which key wins.
5. Click **Add Key**, then **Save Input Map**.

The extra key shows under the action's row with where it works. Click
**Remove** to take it away.

## When two keys clash

Two keys clash when they're as specific as each other and can run on the
same key press: **R** for both **Move** and **Scale**, say. Operandi warns
you, marks the key in orange with ⚠, and keeps both. Where both apply,
your own key runs instead of the factory one. Click **Remove it from …**
to take the key off the other action, **Keep Both** to close the warning,
or **Undo** to put your action's key back.

Only a key Operandi can't use blocks **Save Input Map**: one it can't
read, or one the **File** menu keeps. Those show in red.

## What gets saved

Operandi saves only the keys you changed, added or took away. Keys that
new versions add arrive by themselves, unless one would clash with a key
of yours: then yours keeps it and the new one starts without a key.

A layout can have keys of its own, which work only in that layout. Pick
**This layout** under **Keys for**. Extra keys are always global.

## Related

- [Keyboard shortcuts](../reference/keyboard-shortcuts.md): every factory key.
- [Pie menus](pie-menus.md): give a pie a key.
- [Items list](../panels/items-list.md)
