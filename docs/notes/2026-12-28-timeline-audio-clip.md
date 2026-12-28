## What's new

- **File > Load Audio to Timeline…** puts a WAV file on the timeline and saves it with the scene. Move the folder that holds both and the scene still finds its sound. If the file is missing, a message says which one.

## Build log

- Stage 1 of the timeline sound spec (TA-01..13, branch timeline-audio-clip): `anim/timeline_audio.rs` (data, edits, finding the file), `files/timeline_audio_ui.rs` (panel, missing note), `operandi.audio.*` commands, `timeline_audio.feature`. New dependency `hound` (Apache-2.0). Tests: `tests/timeline_audio.rs`, `timeline_audio_ui_tests.rs`. Nothing plays yet, so Start Time, Scrub and Mute have commands but no fields; the waveform (stage 2) and playback (stage 3) wait for the spec. Not hand-checked.
