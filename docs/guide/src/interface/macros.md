<!-- help-ids: macro.record, macro.replayRecorded, macro.recordUICommands, macro.saveRecorded, macro.storeRecorded, macro.createFromHistory, macro.run, macro.runFile, attr.formWorkbenchAddRecordedMacro, script.mapKey, operandi.macro.open, operandi.macro.rename, operandi.macro.describe, operandi.macro.setLine, operandi.macro.delete, operandi.macro.duplicate, operandi.macro.save, operandi.macro.addFromHistory, operandi.tool.nextDrag, operandi.actionCenter.place ; template: concept ; since: 0.1.1 -->
# Macros

A macro is a list of commands that run one after another. Record one while
you work, then replay it, or keep it on a button or a key.

## Record a macro

The recorder is the red ring at the right end of the **Command** line, at
the bottom right of the window.

1. Click the ring. Four buttons take its place.
2. Click the ring again to start. The button lights up with a black square
   while it records.
3. Do the steps you want to repeat. An open tool is dropped first.
4. Click the square to stop. The status line says how many lines it holds.

**Undo** while you record takes the undone step out again. Starting a new
recording empties the last one.

What you select while you record is part of the recording: clicks, lassos,
the selection mode and the items you pick. It is kept by number, so a replay
picks polygon 5 again, wherever polygon 5 is on that mesh. To use a macro on
any mesh, select first and record after that.

Element Move drags aren't recorded yet, and neither are picks in **Materials**
mode or of single UV points. When a recording lacks something, the status
line names it as you stop.

## Replay it

- Click the triangle to run the recording once.
- Hold the triangle for **Replay Repeat** and type how many times to run it.

A replay works on what is selected now, unless it selects something itself.
All of it is one step to undo, also when it runs many times. A tool that was
on is on again afterwards. If a line fails, everything the macro did is undone
and the status line says which line it was. Press **Esc** to stop a long one;
that undoes it too.

## Keep it

Click the button with three lines:

| Choice | What it does |
|---|---|
| **Save Macro…** | Saves the recording as a file (`.lxm`) to share. |
| **Store Macro…** | Keeps it in your own list under a name. |
| **Run Macro…** | Runs a macro file. |
| **Record interface commands** | **Automatic** and **Never** leave out commands that only change the window, such as opening a panel. **Always** records them. |

Your stored macros are in the **Command History** panel (**F5**), under
**Scripts**. Double-click one to run it. Right-click it for **Rename**,
**Run**, **Describe…**, **Delete**, and **Map Script to Key…** to give it a
key. **Duplicate Macro** makes a copy, **Save Macro…** writes it to a file,
and **Add Commands from Command History to Macro** adds the lines you
selected under **History**. Open a macro with its triangle to see its commands; right-click one to
**Edit Line**, **Run Line** or **Remove Line**.

## Make one from what you just did

1. Open the **Command History** and click **History**.
2. Click the first line you want, then **Shift**-click the last one.
   **Ctrl**-click adds or removes one line.
3. Right-click them and choose **Macro from History…**.

## Put it on a button

1. Record a macro.
2. Open [the Workbench](form-editor.md#the-workbench) and click **Edit
   Workbench**.
3. Click **Add Recorded Macro and Store in Config** to keep it in your list,
   or **Add Recorded Macro and Save to File** to keep it in a file.

On a pie, set what a slot **Holds** to **Macro** and choose one of your
[stored macros](pie-menus.md).

Any button, menu entry, key or pie slot can run a stored macro: give it the
line `@{My Macro}`, with your macro's name. `@{/path/to/file.lxm}` runs a file.

## Write one yourself

A macro file is plain text. Its first line is `#LXMacro#`, then there is one
command per line:

```
#LXMacro#
# Bevels what is selected by the amount you give.
tool.set poly.bevel on
tool.attr poly.bevel shift %1
tool.set poly.bevel off
```

- A line that starts with `#` is a note.
- `%1` is the first word after the macro's name, `%2` the second:
  `@{My Bevel} 0.2`. Write `%%` for a percent sign. Put an argument with
  spaces in quotes or braces. More arguments than the macro has is an error.
- A macro can run other macros.

The [command list](../reference/commands.md) has every command.
