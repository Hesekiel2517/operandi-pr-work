## What's new

- **Storm, Arnold and 3Delight** get the whole material, blended and layered
  image maps included, instead of one plain value or one image map per
  setting. Patterns, varying gradients, occlusion, bump and displacement still
  don't come through, and Storm on the Mac still simplifies materials with
  image maps.
- **Transparent Amount** driven by an image map cuts the right parts away in
  Hydra renderers. It used to come out inside-out.
- **Colorspace** set on an image is followed in Hydra renderers and in USD and
  MaterialX export. It used to be ignored there.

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
  Shown on Linux (OpenGL) and on an M1 Max (Metal): black without it, right
  with it. The Mac keeps the UsdPreviewSurface form for materials with image
  maps until many-layered ones are timed there.
- Start time: OpenUSD's `_GatherUpstreamNodes` (hdMtlx.cpp) follows every wire
  without noting the nodes it has been to, so reading the layers below twice
  doubled its work per layer. Blends in `tree_library.rs` now read them once
  (Overlay and Soft Light twice), and `network_simplify.rs` takes out steps that
  do nothing. Storm on Linux, first picture, 40 image layers: 194 s before,
  10 s after (5 s of it is Storm starting).
- `storm_picture_limit` (`ors_stage.cpp`): OpenGL lets one shader read 32
  pictures; with more it doesn't link and the object was black. Materials over
  28 (Storm uses up to 4) are drawn simplified, with a note.
- Tests: `storm_blends_a_half_strength_picture`,
  `a_transparent_amount_picture_cuts_the_right_way_round`,
  `storm_draws_a_material_with_more_pictures_than_it_can_read`,
  `simplified_networks_match_the_tree_at_shading_points`, and
  `the_hydra_kit_renders_an_imported_usdz_material_s_maps` updated. Not run
  with Arnold or 3Delight.
