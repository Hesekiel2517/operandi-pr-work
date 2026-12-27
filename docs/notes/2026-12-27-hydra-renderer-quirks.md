## What's new

- **3Delight** shows gloss, metals and clear coats at their proper strength.
  Glossy surfaces used to come out far too shiny, and every metal white.
- **Fixed** Normal maps lean the right way in 3Delight. The two triangles of a
  face used to lean differently.
- **Fixed** Normal maps in Arnold aren't weakened by a colour conversion any
  more.

## Build log

- 3Delight 2.9.223 measured by hand (issue #2696): `specular_weight` and
  `specular_ior` do nothing in OpenPBR and the gloss reflects all it gets; a
  metal ignores its colour; a coat reflects everything; a normal map leans
  along each triangle's edges.
- `delight.cpp` in the Hydra helper rewires the finished stage for 3Delight
  alone: the share to reflect (Schlick's form, by angle) goes into
  `specular_color` and `coat_weight`, a metal becomes gloss of its colour, and
  the UVs' directions go on the mesh as `<uv>_tangent` and `<uv>_bitangent`
  vectors. `OPERANDI_3DELIGHT_WORKAROUNDS=0` turns it off, `1` turns it on for
  every renderer. Left: a coat darkens and blurs what is under it less than it
  should, and a metal's edge tint is lost.
- Normal map pictures are read as `ND_image_vector3`
  (`network_pictures::normals_as_vectors`), so Arnold doesn't take them for
  colours. Ones with alpha, or mixed with other layers, stay colours.
- `scripts/merge-check.sh` builds the Hydra helper, whose tests skip
  themselves, and count as passed, without it.
- Tests: `a_metal_keeps_its_colour`, `a_clear_coat_reflects_only_its_share`,
  `a_normal_map_leans_along_the_uvs`, and
  `a_dielectric_reflects_only_its_fresnel_share`, which was ignored until now
  (all need 3Delight); `storm_leans_a_normal_map_along_the_uvs` also draws what
  3Delight is sent.
