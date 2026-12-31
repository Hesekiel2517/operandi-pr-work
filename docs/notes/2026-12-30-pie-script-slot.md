## What's new

- **Put a Python script on a pie.** In the Form Editor, a pie slot can now hold a
  **Script**: click **Choose File…**, pick your `.py` file, and the slot runs it.

## Build log

- Holds > Script on a pie slot (Jason 2026-12-30, branch pie-script-slot; UIC-309).
  The slot stores the line that already worked when typed, `operandi.python.run
  file:{...}`, so saved pies and exports are unchanged.
  `form_editor_script.rs`; new command `operandi.form.chooseScript`.
- A label the user typed stays; an empty one, or the old script's name, becomes the
  new script's name.
