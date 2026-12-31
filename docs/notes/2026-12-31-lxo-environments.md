## What's new

- **HDRIs in LXO scenes** come in. A scene's environments open with their
  picture, material colors, **Intensity** and visibility switches, and the
  picture sits the same way round as in the file, in the 3D view and in
  Cycles.
- **File > Import** keeps your own sky. The imported file's environment
  goes below it in the Shader Tree; before, an imported Operandi scene's sky
  replaced yours.

## Build log

- #3050 (branch lxo-environments): the LXO reader never read environments.
  `lxo/environment_import.rs` reads them through the texture converter;
  values by LEV-30, 31 (`RawItem::unset`), order by LEV-60, 61.
- Skies from LXO files lie as measured (LEV-10 to 22):
  `render/sky_placement.rs`, switched by `TextureLocator::measured_sky`
  (scene feature `measured_skies`). Light Probe is an angular map there. All
  other skies draw as before.
- **Rerun `scripts/build-cycles.sh`** (ABI 55): the bridge has a third
  picture reading, the angular map, built from nodes in front of Cycles'
  mirror ball.
- Import order: `preset/import_scene.rs` `keep_own_sky` (LEV-50).
- Tests: `lxo_environments` (with `skies_lie_where_the_reference_puts_them`,
  34 measured directions in each of four scenes),
  `an_angular_map_matches_the_viewport`,
  `sky_pictures_render_where_the_viewport_has_them` (renders, needs Cycles),
  `angular_map_unwraps_to_latitude_longitude`.
- Not built: see `docs/questions/lxo-environments.md`. Not hand-checked.
