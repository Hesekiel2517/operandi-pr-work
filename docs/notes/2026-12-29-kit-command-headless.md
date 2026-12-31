## What's new

- **Render with no window** using a renderer that runs as its own program,
  such as Octane: `operandi-mcp --kits` with a recipe renders a scene file
  without opening Operandi. Each such kit needs an update first.

## Build log

- Command renderers, step 3 of 3 (branch kit-command-headless, on top of
  kit-command-views). `--kits` now loads the renderers of the kits that are
  on, and starts the Python of those with a renderer `command`
  (`operandi-mcp/src/kits.rs`). `render_by_command.rs` runs the command and
  gives the kit its turns while the frame renders.
- Without `--kits` nothing changed: only the bundled kits' renderers.
- `live_command` is not used without a window.
- Tests: `operandi-mcp/tests/kits.rs`, with the example kit `dot_render`.
