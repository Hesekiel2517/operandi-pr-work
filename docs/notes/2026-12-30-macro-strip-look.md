## What's new

- The macro recorder's **Record** button is a flat red ring. While it
  records, the button lights up in the highlight color with a black square.
  **Replay**, the options and the **Script Console** have their own icons.

## Build log

- Recorder strip look (Jason 2026-12-30, #2778, UIC-234, branch
  macro-strip-look). Ring and square are drawn in `macro_panel.rs`; the
  other three are icon studio icons (`macro-replay`, `macro-options`,
  `script-editor`) and replace the drawn placeholders.
- With the strip folded, the button stops a recording in one click; it used
  to only unfold the strip.
