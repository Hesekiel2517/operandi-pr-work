## What's new

- A tool that is on when you run a macro is on again afterwards.
- Right-click a macro in **Scripts** to duplicate it, save it as a file or
  add commands to it from the **History** tab.
- Macro arguments keep their spaces, and too many of them is an error.

## Build log

- Macros against the measured rules (#2778, MGP-51, 55, 70, 74, 81, 84, 86,
  branch macro-parity). `macro.record` takes state:; saving, storing or
  replaying ends the recording. New: `operandi.macro.duplicate`,
  `operandi.macro.save`, `operandi.macro.addFromHistory`.
- Not built: an unknown command found before the first line runs (MGP-75), a
  bare file name after `@` (MGP-60), kit macros.
