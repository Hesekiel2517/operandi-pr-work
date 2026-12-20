<!-- help-ids: operandi.form.newGroup, operandi.form.new, operandi.form.add, operandi.form.addForm, operandi.form.addDivider, operandi.form.move, operandi.form.set, operandi.form.delete, operandi.form.select, operandi.form.find, operandi.form.preview, operandi.form.export, operandi.form.revert ; template: concept ; since: 0.1.0 -->
# The Form Editor

Every menu, tool bar, toolbox tab and pie in Operandi is a **form**: a list
of buttons, sub-menus and dividers. The **Form Editor** (**System > Form
Editor**) is where you change them or make your own.

The window has a bar along the top and three columns under it.

| Part | What it does |
|---|---|
| **Top bar** | **Search** narrows the Library to forms whose name, id, buttons or commands match. **Find on Screen**: click any button in the window and its form opens here instead of the button running (**Esc** stops). **+ New** makes a form or a group. |
| **Library** (left) | Every form, in groups. Each shows its name, with its id in grey after it. An orange dot means it has your changes. A sub-menu sits indented under the menu that opens it. Click a form to open it. |
| **Canvas** (middle) | The open form, drawn the way it shows: a menu as a menu, a tool bar as a row of buttons, a toolbox tab as a column, a pie as its ring. You edit it right on the drawing. |
| **Inspector** (right) | The settings of what you clicked on the canvas, in sections that fold. |

## Editing a form

- **Select** a button: click it on the canvas. Its settings show in the
  Inspector. Click the empty space around the drawing to select the form
  itself.
- **Move** a button: drag it. An orange line shows where it will land.
  The **↑** and **↓** buttons in the Inspector move it one place too.
- **Open a sub-menu**: double-click it, or click its name next to
  **Opens** in the Inspector. The path above the drawing shows the menus
  it sits in; click one to go back up.
- **Add** with the row under the drawing. Each goes after the selected
  button, or at the end when none is selected:
  - **Command…**: type a command line and press **Enter**, or pick one you
    ran recently.
  - **Sub-menu…** (**Sub-form…** outside menus): type a name to make a new,
    empty one, or pick a form you already have.
  - **Divider** puts a line between buttons. In a toolbox tab it is
    **Section**: a titled divider whose buttons fold under its title.
- **Delete** the selected button with **Delete** in the Inspector.

## The Inspector's sections

For a button:

- **Button**: its **Label**, the **Command** it runs (with **Pick**, to
  take the command from any button in the window, and recent commands),
  **Tooltip**, **Icon** and **Shortcut**.
- **Look** (not in menus): **Width**, **Toggle** and **Pop-up**.
- **When It Shows**: the **Level** it shows from (Basic, Standard or
  Advanced). A divider can also show only when a condition holds.
- **Advanced** (folded at first): in menus, the **Key Equivalent** the
  macOS menu bar shows.

For the form itself:

- **Form**: its **Name**, the **Group** it sits in and its **Style**.
- **Look**: **Icons**, **Icon Size**, **Columns**, **Customizable
  Workbench** and **Keys in Compact**. A toolbox tab also has the tool
  bar's **Tool Bar Buttons** (see [The tool bar](tool-bar.md)).
- **When It Shows**: a condition the form shows only under.
- **Advanced** (folded at first): **Slot In Form** puts this form at the
  head or tail of another form.
- **Save Form to File…** saves the form to its own file to share.

A pie has a **Pie** section instead of **Look**, with its key and **Export
Pie…**. See [Pie menus](pie-menus.md).

## Making your own

1. Click **+ New** at the top right.
2. Pick **Menu**, **Tool Bar**, **Toolbox Form**, **Pie** or **Group**.
3. Type a name and press **Enter** or click **Make**. A new form opens on
   the canvas, empty (a pie with eight empty slots), ready to fill.

**Import Pie…** in the same pop-up reads a pie file saved with **Export
Pie…**.

## Undo, Revert and Try It

Above the drawing:

- The form's name, and whether it is **Shipped** (it came with Operandi),
  **Shipped · edited**, or **Your form**.
- **Undo Edit** takes the last change to this form back.
- **Revert to Shipped** drops all your changes to a form Operandi came
  with. On a form you made, the same button is **Delete Form**.
- **Try It** shows the form working under the drawing, so you can click
  its buttons and see what they do.

Your changes are kept as your own copy of the form, in Operandi's data
folder. The shipped form is never changed, so **Revert to Shipped** always
works.

## Related

- [The tool bar](tool-bar.md)
- [Pie menus](pie-menus.md)
- [Menus](../menus/index.md)
- [Commands](../reference/commands.md)
