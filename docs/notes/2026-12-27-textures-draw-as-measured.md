## What's new

- **New and imported textures sit where Modo puts them.** **Repeat U**,
  **Repeat V** and **UV Rotation** now work from the middle of a picture.
  **Planar** on X and Y is no longer mirrored, pictures show on **Solid**,
  **Brightness** adds instead of multiplying, and **Low Value** and **High
  Value** work on colors too. Scenes you saved before keep their look.
- **Weave** has ten rounded yarns per unit, and comes in from LXO scenes.
- **Repeat U** and **Repeat V** are greyed out for a **Planar** picture,
  which doesn't use them. Change its **Size**.

## Build log

- LTL-12..17, 33, 61, 61b, 90..95 (branch textures-draw-as-measured). A saved
  `measured` marker sits on `TextureLocator`, `ImageSettings` and
  `Pattern::Weave`: on for new and imported things, off in any file without
  it. Placement and picture adjustments stay `Expr` trees, so the 3D view,
  Cycles, OSL, MaterialX and bakes follow; only Weave has code per back end.
- `Placement::of_picture` is where Solid becomes Cubic for pictures. Patterns
  keep their placement (not measured); Weave only changes shape.
- Pictures carry a UV offset to glTF, LWO, MaterialX, USD and Hydra, because
  a repeat about the middle is a repeat plus a shift. `operandi_usd.h` is ABI
  13. `operandi_cycles.cpp` changed with no ABI bump: rerun
  `scripts/build-cycles.sh` or a new Weave draws the old way in Cycles.
- Imports of glTF, MaterialX and texture sets mark a layer measured only when
  its placement fits; otherwise it keeps the old rules and the same look.
  Environments start with the old placement (not measured).
- Files older than image settings (version 14 and before) read as not
  measured (`settings_before_version_15`).
- Open: `docs/questions/lxo-texture-layers.md`, LTX-Q08.
