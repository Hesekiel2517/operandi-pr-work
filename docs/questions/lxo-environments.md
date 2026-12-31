# Environments in LXO scenes

Spec: LXO-ENVIRONMENTS.md v2 (LEV-01 to 94, 2026-12-31). Issue #3050.

- **LEV-Q01 (open, for the maintainer).** Light Probe is measured as an
  angular map (LEV-10), but one chosen in Operandi draws as a mirror ball.
  Should new ones change too? Until then only skies read from LXO scenes
  use the measured drawing (`render/sky_placement.rs`).
- **LEV-Q02 (open).** The Daylight sky's own formula (LEV-93), and Water and
  Layer fog (LEV-94). A daylight sky comes in as a 4 Color Gradient and fog
  stays out; the import report says so.
- **LEV-Q03 (open).** Triplanar on a sky, and a sky picture with alpha. The
  first draws as Spherical, with a line in the report; the second as every
  sky picture here.
- **LEV-Q04 (open).** Do files from older versions write an environment
  differently? The rules were measured on 17.1; a scene from 16 has the same
  items and channels.
- **LEV-Q05 (open).** That File > Import keeps the open scene's own sky was
  measured with the import command (LEV-50), not through the window. Ours
  does the same for every file type (`preset/import_scene.rs`).

Measured, not built (the import report lists each): Planar, Cylindrical,
Cubic and Box on a sky (LEV-70), repeats and picture rotation (LEV-71), a
Spherical locator's position and uneven scale (LEV-23, 24), picture
adjustments (LEV-82), groups and masks in an environment (LEV-81).
