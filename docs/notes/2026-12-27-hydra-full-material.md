## What's new

- **Storm, Arnold and 3Delight** get the whole material, blended and layered
  image maps included, instead of one plain value or one image map per
  setting. Patterns, varying gradients, occlusion, bump and displacement still
  don't come through, and Storm on the Mac still simplifies materials with
  image maps.
- **Transparent Amount** driven by an image map cuts the right parts away in
  Hydra renderers. It used to come out inside-out.

## Build log

- The render snapshot's materials carry `network`: standard MaterialX nodes
  from the form USD export writes (`tree_standard`, now through core's
  `materialx/network.rs`), made in `operandi-cycles` `snapshot_network.rs`.
  The Hydra helper writes it as UsdShade prims (`NetworkWriter`). The flat
  form stays as the fallback, and for UsdPreviewSurface.
- `geometry_thin_walled` was sent as a number, which the helper ignored.
- Vertex map attributes reach the stage as `attr_<name>` primvars.
- Storm drew MaterialX image maps black where a triangle's UVs have no area
  (a mesh with no UVs has them all at 0, 0): it divides by zero working out
  the tangent. `open_collapsed_uvs` in `ors_stage.cpp` gives them a sliver.
  Reproduced and fixed with OpenGL on Linux. The Mac keeps the
  UsdPreviewSurface fallback until it is checked there with
  `OPERANDI_HYDRA_MATERIALX_IMAGES=1`.
- Tests: `storm_blends_a_half_strength_picture`,
  `a_transparent_amount_picture_cuts_the_right_way_round`, and
  `the_hydra_kit_renders_an_imported_usdz_material_s_maps` updated. Not run
  with Arnold or 3Delight.
