# `commands/`: command handlers, history, MCP and Python (app)

Where registry commands meet the app: the handlers that run each command,
the command line, the Command History panel, the MCP bridge inside the
running app, Python scripting, and the whole-app checks that hold
commands, menus and the User Guide together.

## Start here

- `command_handlers.rs`: the app's handler for every registry command.
  `execute` looks a command up and runs it. Also `answers` (lit or greyed
  per command) and the menu answers.
- `command.rs`: the app's command vocabulary. Modelling behaviour stays in
  core's `Editor`.
- `command_history.rs`, `command_history_ui.rs`: command records and the
  Command History panel.
- `default_key_commands.rs`: the commands behind the reference's default
  keys that had none (parenting, Add Locator, channel selection, handle
  keys, repeat).
- `macro_selection.rs`: what was selected during a recording, as lines.
- `macro_recorder.rs`: which lines join a macro recording and which Undo
  takes out. `macro_run.rs`: runs a macro, over several frames when it is
  long. `macro_store.rs`: the Macros folder. `macro_ui.rs`: the `macro.*`
  commands and their dialogs. `macro_panel.rs`: the recorder's buttons and
  the Scripts tab.
- `mcp.rs`, `mcp_pointer.rs`: Window > MCP Bridge, answering bridge
  requests against the scene on screen, including pointer strokes so an
  agent can test painting.
- `python_ui.rs`: Script Console, Run Script, the scripts menu.
- `view_camera.rs`: `operandi.view.camera` for kits.
- `qa.rs`: an opt-in render harness for QA captures (never on in shipped
  builds).
- `i2_route.rs`, `identity_audit.rs`: identity plumbing.

## The whole-app checks (these live here)

- `command_contract_tests.rs`: runs every undoable registry command and
  checks undo, redo and save/reopen agree. Known failures are listed in
  `KNOWN` with what goes wrong.
- `monkey_tests.rs`: seeded random user sessions. A failure prints the
  seed and its shortest failing steps; replay with
  `OPERANDI_MONKEY_SEED=<seed>`.
- `command_registry_tests.rs`: the registry against the typed parser and
  every drawn button and menu entry (UIC-164; known gaps in
  `command_registry_gaps.rs`).
- `guide_menus_tests.rs`, `guide_shortcuts_tests.rs`,
  `guide_python_tests.rs`: the User Guide's menu, shortcut and scripting
  pages must match the code.

## Testing

`scripts/check-fast.sh command_contract`, `... monkey`, `... command_registry`.

## Gotchas

- A new command is covered by the contract and monkey tests the day it
  lands. If it fails for a reason you can't fix now, add it to `KNOWN`
  with the reason rather than skipping it.
- Changing a menu or shortcut can fail a guide test. That's on purpose:
  update the guide page in the same branch (UIC-300).
