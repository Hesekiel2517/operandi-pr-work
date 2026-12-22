# `shots/`: the shot list (core)

One row per shot: code, name, camera, frame range, the pass it picks in
each pass group shown as a column, note, status, and render names from a
template. It sits on top of Render Passes
([`render/render_passes.rs`](../render/render_passes.rs)). The panel lives
in the app's [`render/shots_ui.rs`](../../../operandi-app/src/render/shots_ui.rs).

## Start here

- `shot_list.rs`: the saved data (`Scene::shots`, native v182) and the
  limits a file is checked against.
- `shot_activate.rs`: entering and leaving a shot, and `sync` (run after
  every undo step), which drops picks of deleted passes and cameras.
- `shot_commands.rs`: the `operandi.shot.*` commands.
- `shot_csv.rs`: the list as CSV, both ways, matched by shot code.
- `shot_render.rs`: pass combinations, output name templates and the
  batch runs the app's pass renderer plays.

## How it fits

- **A shot only picks, it never stores changes.** Entering one activates
  its pass in each shown group, sets the render camera and the scene
  range. Editing a light afterwards edits the scene or the active pass,
  as without shots, so every shot that picks that pass sees the change.
- Leaving puts the range and render camera back; passes stay switched,
  as after any pass switch.
- Several passes picked in one group render once per combination
  (product stills); `skip` leaves combinations out.
- CSV lists inside a cell use `|` (`Oak|Walnut`), never the field
  separator.

## Testing

- `tests/shots.rs`. Run: `cargo test --locked --workspace -- shots::`.

## Gotchas

- `Shot::passes` keeps picks for a group that is hidden again; entering
  and rendering only use shown groups (`Shots::groups`).
- Spec questions: SHOT-Q1.. in docs/SPECIFICATION_QUESTIONS.md.
