# `anim/`: animation UI (app)

The app's side of animation: the timeline strip, key routing (which keys
are animation keys), the channel panel and channel rows, the Channel
Links window, the Clips chooser and Playblast output. The data and edits
are in core's [`anim/`](../../../operandi-core/src/anim/README.md).

## Start here

- `timeline.rs`: the timeline strip (ruler, current time, key ticks,
  markers, playback).
- `anim_ui.rs`: Input Map actions, the status light, playback in the
  frame loop.
- `anim_keys.rs`: the one place that decides whether a key press is an
  animation key here.
- `channel_panel_ui.rs`, `channel_row.rs`: the channel panel and its
  value field.
- `channel_links_ui.rs`: Channel Links (driven and driver).
- `clip_picker.rs`, `playblast_output.rs`, `anim_switch.rs`.
- `playblast_alpha.rs`: transparent Playblast reads the posed 3D view's
  GPU target. The recorded view must draw each pose before readback.

## Testing

`anim_ui_tests.rs`, `channel_panel_tests.rs`,
`animated_scene_frames_tests.rs` (scrubbing a heavy imported shot). Run
`scripts/check-fast.sh anim_ui`.

## Gotchas

- Animation UI always shows (no Experimental switch since 2026-11-24);
  `OPERANDI_ANIMATION=0` turns it off for development only.
- Scrubbing must stay fast on heavy scenes; the frames test guards it.
