# `shots/`: the shot list (core)

Shots, takes, Looks and clips: a list of shots and product stills, each
with notes, status and versions (takes), that switches the scene's Looks,
camera, frames and animation when you enter one. The panel lives in the
app's [`render/shots_ui.rs`](../../../operandi-app/src/render/shots_ui.rs).

## Start here

- `shot_list.rs`: the saved data (`Scene::shots`, native v180): sequences,
  shots, takes, clips, strips, and the limits a file is checked against.
- `clip_stack.rs`: compiling a take's strips (blend modes, loops, speed,
  weight ramps, fades, masks, time maps, item rebinding) into plain key
  curves.
- `shot_activate.rs`: entering and leaving a shot, and `sync` (run after
  every undo step), which moves key edits back into the clip.
- `shot_commands.rs`, `clip_commands.rs`: the commands
  (`operandi.shot.*`, `operandi.sequence.*`, `operandi.take.*`,
  `operandi.look.*`, `operandi.clip.*`, `operandi.strip.*`).
- `shot_csv.rs`: the list as CSV, both ways, matched by shot code.
- `shot_render.rs`: product matrices, output name templates and the
  batch runs the app's pass renderer plays.

## How it fits

- A **Look** is a render pass group (render_passes.rs) listed in
  `Shots::looks`; its passes are the options. Entering a shot activates
  one pass per Look, so everything render passes can override works.
- A **clip** stores key curves keyed by channel. It belongs to no actor:
  any item's channels can be in it, and a strip's `bind` moves them onto
  other items.
- The stack is **compiled, not evaluated per frame**: entering writes
  ordinary curves into `Scene::animation`, so playback, the graph editor,
  render ranges and every exporter see plain keys. What those channels
  held before is kept in `Active::base`, and leaving puts it back.
- A stack that is one unchanged strip (or tweak mode) is copied key for
  key, shifted in time; `sync` then writes edits back into the clip in
  clip time. Any other stack is sampled once per frame, and edits to it
  are overwritten when it is compiled again (the panel says so).

## Testing

- `tests/shots.rs`. Run: `cargo test --locked --workspace -- shots::`.

## Gotchas

- Every command that changes the shot list recompiles the active shot in
  the same undo step (`shot_args::step`).
- Delete a shot, take or clip that is playing: leave first
  (`leave_if_inside`), or its base animation is lost.
- Rotations mix per component, not as quaternions (SHOT-Q4).
- Spec questions: SHOT-Q1.. in docs/SPECIFICATION_QUESTIONS.md.
