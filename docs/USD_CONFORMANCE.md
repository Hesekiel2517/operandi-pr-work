# USD export conformance

Is the USD Operandi writes clean, standard USD that other programs
accept? (Issue #226; Operandi isn't becoming USD-native, its exports just
have to be good citizens.) Results below are from 2026-11-30, branch
`usd-conformance`.

## The samples

`fixtures/usd/conformance/` holds Operandi's own exports of nine scenes,
written by `crates/operandi-usd/src/conformance_tests.rs`:

| Sample | What's in it |
| --- | --- |
| `animation.usda` | The bouncing ball: transform time samples over 24 frames |
| `curves.usda` | Every curve kind (linear, bezier, B-spline, NURBS, catmullRom; open and closed) with widths, beside a quad |
| `hierarchy.usda` | Groups in groups, an item under a mesh item, a hidden item, a hidden group, a camera in a group |
| `instances.usda` | Two Mesh Instances and a 20-copy scatter written as a PointInstancer |
| `lights.usda` | A camera and every light: distant, sphere, spot, rect, portal, cylinder, photometric (IES), mesh light, dome |
| `materials.usda` | Preview Surface with an image texture |
| `materialx.usda` | The Blender-made USD-T1 scene read in and written out: OpenPBR MaterialX networks with three textures, instances, a SubD cage, a hierarchy |
| `mesh.usda` | Two UV sets, material subsets, parts and selection sets, weight/typed/colour maps, a blend shape |
| `skinned.usda` | An arm bound to a skeleton, its elbow animated (UsdSkel) |

Rewrite them after a deliberate export change:
`OPERANDI_USD_CONFORMANCE_UPDATE=1 cargo test -p operandi-usd --features usd committed_samples`.

## Automatic checks

- **Mac** (`cargo test -p operandi-usd --features usd conformance`, part of
  the merge check): every sample is exported fresh as .usda, .usdc and
  .usdz and run through OpenUSD's validation framework (UsdValidation, the
  validators `usdchecker` runs) inside
  Operandi's own bridge, plus Operandi's extent rule (every Boundable prim
  has the extent OpenUSD computes, at every time it changes). Any error
  fails. The same run fails when the committed samples are out of date,
  checks the model kinds, and checks export → import → export (below).
- **Cloud CI** (`USD conformance` job in `.github/workflows/ci.yml`):
  `scripts/usd-conformance-check.py` runs pip's `usd-core` 26.11 (a newer
  OpenUSD, Pixar's build) over the committed samples: the same validators
  plus the extent rule. That build has no MaterialX, so its "unknown
  shader" findings for MaterialX `ND_` nodes are listed as warnings, not
  failures; the Mac run checks them.

Why the validator runs in the bridge (C++) rather than as `usdchecker`:
Blender's OpenUSD library pack, which the app already links, includes
the validation framework (26.08), so the Mac test needs no Python, no
extra download, and runs the same OpenUSD the app writes with. The
pip `usd-core` route covers the machines without the Mac's libraries
(and a second OpenUSD version). `usd-core` has no `usdchecker` command,
so the script calls the same Python API it uses.

## Model kinds and extents

- Kinds (`kind.rs`): `/root` is an `assembly`; an item under `/root` or a
  `group` is a `component` when it holds geometry of its own (mesh,
  curves, Mesh Instance, PointInstancer), a `group` when only items below
  it do, and gets no kind otherwise (cameras, lights, empty locators).
  Nothing below a component has a kind. `_materials`, `_prototypes` and
  `Environment` have none.
- Extents: meshes as before; curves now include half their widths (as
  OpenUSD computes them); point instancers, boundable lights (sphere,
  rect, disk, cylinder, portal) and skel roots get OpenUSD's own extent,
  with a time sample wherever their inputs change (a skinned arm's root
  follows the bend).

## Export → import → export

`export_import_export_writes_the_same_usd`: every sample exported, read
back and exported again gives the same text, numbers equal to float
rounding (relative 1e-5; -0 is 0). Documented differences:

1. A material that went out as Preview Surface only (one with no material
   group, such as the scene's base material) comes back as a MaterialX
   graph material, so the second export also writes its MaterialX network
   (OpenPBR + image nodes) beside the Preview Surface. The comparison
   leaves MaterialX networks out for the first round trip.
2. A third pass changes nothing (checked with MaterialX included).

## Results, 2026-11-30

| Check | Result |
| --- | --- |
| OpenUSD 26.08 validators (Operandi's bridge), usda/usdc/usdz | 0 errors, 0 warnings |
| OpenUSD 26.11 validators + extent rule (`usd-core`, CI script) | 0 errors; 8 MaterialX "unknown node" warnings (no MaterialX in that build) |
| Houdini 22.0.508's `usdchecker` (OpenUSD 26.05, with MaterialX) | "Success!" on all nine |
| Houdini `usdview`, Solaris (LOPs) | **Not run**: `usdview` and `hython` need a Houdini licence and none was found on this Mac ("No licenses could be found"). `usdtree` (no licence) shows the hierarchy and kinds as expected |
| Blender 5.2.2 (OpenUSD 26.03), `scripts/usd-conformance-blender.py` | All nine: same objects by type and world position, same materials, image textures, dome as World, animation (below) |
| Maya (mayaUSD) | **Untested**: Maya isn't available |
| `usdview` from OpenUSD itself | Not available on this Mac (pip `usd-core` has no imaging) |

Blender details: meshes, curves (as Curves objects), cameras, lights,
Mesh Instances (as collection instances), the PointInstancer (as a point
cloud instancing the prototype), the skeleton (Armature with the mesh
parented) and the ball's motion (Transform Cache) all come in at the
places the USD says, Y-up turned to Z-up. Blender's own limits, not the
files': cylinder, portal and photometric lights come in as point lights
(no IES), the mesh light as a plain mesh, and hidden prims are skipped
(its "Visible Primitives Only" default).

Problems found and fixed on this branch:

- Meshes with blend shapes but no skeleton had UsdSkelBindingAPI outside
  any SkelRoot (`SkelBindingApiValidator`): `/root` is now a SkelRoot then.
- `.usdz` held a Radiance `.hdr` environment and `.ies` files, which USDZ
  can't hold (`FileExtensionValidator`): the environment is EXR there and
  IES profiles are left out with a note.
- IES files were named by their absolute path on this computer: now copied
  into `<name>_textures/` and named relative to the file.
- Missing extents (PointInstancer, lights, SkelRoot) and curve extents
  without widths.
- OpenUSD didn't know UsdPreviewSurface in Operandi's build (the
  `usdShaders` and `sdrGlslfx` plugins weren't shipped): `build-usd.sh`
  now copies them.
- Round trip: an item's curve-only points were also written into its
  mesh prim and came back twice; a photometric light came back with a
  45° cone; the render camera picked up a resolution of its own from its
  film shape.

## Checking by hand

Open each sample in `fixtures/usd/conformance/` (keep the `*_textures`
folders next to them) and compare with what the table above says is in
it.

- **usdview** (`usdview fixtures/usd/conformance/lights.usda`): the
  prim browser shows `/root` (kind assembly) with one item per Operandi
  item; meshes shaded with their materials (Storm draws Preview
  Surface); the camera under **Camera**; lights in the viewport; play the
  animation and skinned samples over frames 0-24.
- **Houdini Solaris**: a **Sublayer** (or **Reference**) LOP pointing at
  the file. Scene Graph Tree: same prims and kinds; **Scene Graph
  Details**: extents on the light and instancer prims; the camera is
  listed in the viewport's camera menu; Karma or Storm shows the lights
  and materials. `usdchecker <file>` from Houdini's `bin` should print
  "Success!".
- **Maya** (mayaUSD): **File > Import** or a USD Stage (proxy shape) on the
  file; Outliner shows the same hierarchy; the PointInstancer draws 20
  rocks; materials show in the viewport with textures.
- **Blender**: `Blender -b --factory-startup -P scripts/usd-conformance-blender.py -- fixtures/usd/conformance/*.usda`
  does the comparison and prints ok/FAIL per check; or **File > Import >
  Universal Scene Description** by hand.

Record new results in the table above and in docs/USD_STATUS.md.
