<!-- help-ids: operandi.kit.showInInterface, operandi.kit.keyOn ; template: concept ; since: 0.1.0 -->
# Kit forms and keys

A kit can put its buttons where people already look: in Operandi's own
menus, as a toolbox tab, on a tool bar, in a pie menu. It can bring keys
for its commands too. Both are data in the kit folder, with no code
(`api_version = 2` or later).

When the kit is turned off, everything it added goes away.

`examples/kits/block_shop` has all of it: a **Blocks** toolbox tab, an
entry in the **Item** menu, a pie and a key.

An Operandi from before December 2026 doesn't know these tables and
refuses the kit with `unknown field`.

## Forms

Every menu, tool bar, toolbox tab and pie is a **form**: a `.json` file
that lists buttons. List your kit's form files in `kit.toml`:

```toml
[[form]]
file = "forms/tab.json"     # inside the kit folder
tab = "Blocks"              # optional: makes it a toolbox tab of this name
tool_set = "Model"          # optional: which tool set the tab is in (Model)

[[form]]
file = "forms/item_menu.json"
```

The easiest way to make the file is in the
[Form Editor](../interface/form-editor.md): make a form, fill it, then
export it with `operandi.form.export`. Then change the `id` in the file.
This one adds an entry to the end of the **Item** menu:

```json
{
  "version": 1,
  "id": "kit.block_shop.itemMenu",
  "label": "Block Shop",
  "style": "menu",
  "slot": { "form": "menu.item", "at": "tail" },
  "controls": [
    { "divider": "" },
    { "command": "block_shop.blockout", "label": "New Blockout" }
  ]
}
```

- **`id`** starts with `kit.`, your kit's id and a dot.
- **`slot`** says where it goes: the `id` of the form it joins (the Form
  Editor shows each one in grey), and `head` or `tail` for its start or
  its end. `sort` orders two forms in the same place, lower first. You can
  join any form Operandi comes with, or another of your own, but not
  another kit's.
- A form has a tab or a slot, not both. With neither it doesn't show by
  itself: open it from another form, or as a pie.
- **`command`** can be one of your commands or any Operandi command.
- **`icon`** is the name of one of Operandi's own icons. A kit can't bring
  its own icons yet, so `iconFile` is refused.
- `keyEquivalent` is refused too: use a [key](#keys).

### In a pie

Entries for a pie Operandi comes with fill its **empty** places, in order.
What is already in a pie never moves, because people learn a pie by
direction. Many pies are full; the Kit Manager then says there is no room.
A pie of your own is usually better: give the form `"style": "pie"` and
open it with `operandi.pie.open kit.block_shop.pie`.

### What people can change

Your forms show in the Form Editor under your kit's name. Changing one
makes a copy, as with Operandi's own forms, and **Revert to the Kit's**
drops it again. A copy stays when the kit is off. Its buttons then show in
red until the kit is back.

## Keys

```toml
[[keymap]]
line = "block_shop.blockout"   # what the key runs
chord = "Ctrl+Shift+Alt+N"     # as the Input Map writes it
layout = "Model"               # optional: only in the layout of this name
panel = "view"                 # optional: anywhere view itemsList meshStack channelsList
modes = "polygon,edge"         # optional: vertex edge polygon item
tool = "idle"                  # optional: any idle live
active_tool = "Bevel"          # optional: only while this tool is active
```

**A kit never takes a key that is in use.** If Operandi or the person
already uses the key where yours would work, yours stays off. That holds
later too: when someone gives your key to something else, yours steps
aside, and it comes back if they free the key again. If two kits want the
same key, the kit whose folder comes first by name has it.

Most plain keys are taken, so pick one with several modifiers, or bring no
key and let people choose. **Escape** can't be a kit's key.

The [Input Map](../interface/input-map.md#keys-from-kits) lists every
kit's keys, with what holds a taken one and a button to pick another.

A menu entry shows its key when it names its line in `shortcut`:
`"shortcut": "block_shop.blockout"`.

`key` in `[[menu]]` is still read and not used. It doesn't turn into a key
by itself.

## When something is wrong

One bad form or key doesn't stop the rest of the kit. The Kit Manager
(**System > Kits…**) shows each one as a **Problem** with the file or key
and the reason.

## Hiding a kit's additions

People can keep a kit on and leave its additions out, with **Show in
Operandi's panels and menus** in the Kit Manager or
`operandi.kit.showInInterface id:block_shop show:false`. Your commands,
your panels and the **Kits** menu still work then, so don't make a form
the only way to reach something.

## Related

- [Kit menus and panels](ui.md)
- [Kit commands](commands.md)
- [kit.toml reference](manifest.md#form)
- [The Form Editor](../interface/form-editor.md)
