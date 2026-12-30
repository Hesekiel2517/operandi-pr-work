## What's new

- **Morph Push.** Right-click the picked morph in the Vertex Maps list and choose **Morph Push…** to push its points outward along the surface, all of them or just the selected ones.

## Build log

- Morph Push (Jason, 2026-12-30: "lets get those going"), from MORPH-PUSH.md
  (MCG-01..05): `morph.push distance absolute pushExisting`
  (`scene_items/morph_push.rs`), adding to the first picked morph.
- Angle Correction is greyed out and the morph cage isn't built; neither is
  fully measured (`docs/questions/morph-push.md`).
- Tests: the measured table in `tests/morph_maps.rs`.
