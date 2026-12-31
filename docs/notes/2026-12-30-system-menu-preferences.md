## What's new

- **Input Map is in the System menu now.** On Windows and Linux, **Preferences** and
  **Reset Preferences** moved there from **Edit** too. On a Mac they stay where they were.

## Build log

- #3001 (branch system-menu-preferences; Jason 2026-12-30: right on Windows, Mac
  Preferences is in the correct spot, move the Input Map).
- They are slot forms (LAY-84): `menu.system.settings` (Input Map),
  `menu.system.preferences` and `menu.edit.preferences`, so a menu the user customised
  gets them as well. The two Preferences forms show by the new quiet command
  `operandi.menuBar.is window|system`, which tells whether the menus are in the window
  or in the system's menu bar.
