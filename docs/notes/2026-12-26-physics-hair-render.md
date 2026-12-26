## What's new

- Renders draw strands as real hair: lines from **Grow Strands** (any line with the strands' widths) become round Cycles curves as thick as their widths, shaded with a hair surface in the material's **Base Color** and **Roughness**. Ordinary curves still stay out of renders.

## Build log

- `operandi-cycles/src/strand_export.rs`: a polyline on a mesh with the `widths` weight map becomes curve keys (x, y, z, half the width); missing points take 1 mm. `surface_export.rs` groups strands apart from polygons (same material, own `RenderMesh` with `curve_keys` and `curve_firsts`), so a mesh is either triangles or strands.
- C interface v53: `OcMesh.curve_count`, `curve_keys`, `curve_firsts`, `curve_key_count` and `OcSurface.hair`. `sync_meshes` builds a Cycles `Hair` (Catmull-Rom thick curves) for such a mesh; `build_surface` with `hair` puts a Principled Hair BSDF (Chiang model, direct colouring: Color from Base Color, Roughness and Radial Roughness from Roughness, IOR) in place of the principled BSDF, still wrapped by transparency, fog, node materials and the outputs. Clay and plain-material strands get a hair BSDF of their colour. The strands' surface key carries the hair flag, so the same material on a head and its hair builds two surfaces.
- Chiang rather than Huang: it is the long-standing model on every Cycles device; Huang's elliptical hair needs curve normals we don't send yet.
- Tests: `strand_export::tests` (keys, widths, grouping, lines without widths). Built with `scripts/build-cycles.sh` on an M1 Max Mac: `cargo test -p operandi-cycles --features cycles` passes (285), and a ball with 3000 Grow Strands rendered on the GPU shows round, glossy strands that taper to the tip.
- Not built: motion blur on strands (they render still), strand UVs and per-strand random values for the hair BSDF, melanin and absorption colouring, the viewport drawing strands with thickness by itself (Strand Tubes does that). Builds on the Grow Strands look PR.
