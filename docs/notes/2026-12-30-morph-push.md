## What's new

- **Morph Push.** Right-click the picked morph in the Vertex Maps list and choose **Morph Push…** to push its points outward along the surface, all of them or just the selected ones.

## Build log

- Morph Push (Jason, 2026-12-30: "lets get those going"), from MORPH-PUSH.md
  (MCG-01..05): `morph.push distance absolute pushExisting
  angleCorrection`
  (`scene_items/morph_push.rs`), adding to the first picked morph.
- Angle Correction's length is MCG-03. The morph cage isn't built yet
  (`docs/questions/morph-push.md`).
- Tests: the measured table in `tests/morph_maps.rs`.
