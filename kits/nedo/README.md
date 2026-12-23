# NeDO Cloth kit

Neural cloth for Operandi with **NeDO** (Neural Deformable Optimizer,
Zhou et al. 2026): a 113K-parameter network replaces the inner loop of an
implicit cloth solve, so few iterations give a stable result. The solve
runs on the CPU in the kit's Python part, with a C kernel when one was
built. Where its parts come from: [NOTICE.md](NOTICE.md).

This is the kit's first version: cloth and soft bodies against colliders
and each other, baked over a frame range and played back. See *Not yet*
below.

## Build and install

```sh
kits/nedo/build-kit.sh                 # the C kernel and NumPy, for this computer
scripts/package-kit.sh kits/nedo       # development/kits/nedo-0.1.0-<os>-<arch>.opkit
```

Install the `.opkit` (double-click it, or System > Install Kit…) and turn
it on. From a source checkout: `operandi.kit.install path:{kits/nedo}`.
**Kits > NeDO > Panel** opens the panel.

**Network weights.** The kit ships none. **Get Weights…** (also in
Kits > NeDO) opens NeDO's checkpoints page,
<https://github.com/zhojyu/nedo/tree/main/checkpoints>: download a `.pt`
there and pick it under *Network Weights*. A `.npz` (names as in
`LearnedOptimizer`) or a `.pt` you trained with NeDO's `train.py` work the
same; PyTorch isn't needed. The kit doesn't download for you: kit API 2
reaches no host outside this computer. NeDO publishes its weights under
Apache-2.0, but they were trained on SMPL bodies, AMASS-derived motions
and HOOD / ContourCraft garments, whose terms are for non-commercial
research, so whether you may use them commercially is unclear.

## Use

1. Select the cloth meshes and click **Cloth**. The panel's material
   (density, stretch, area and bend stiffness, friction) is stored on the
   mesh as its `NEDO` tag; **Apply Preset** fills those values first.
2. For a squishy solid, select a closed mesh and click **Soft Body**
   instead: a cage of tetrahedra (*Cage Resolution* cells along its
   longest side) fills it and the mesh rides the cage. Its material is a
   Neo-Hookean solid: density in kg/m³, Young's modulus, Poisson's ratio.
3. Select bodies, floors and props and click **Collider**, with
   *Collider Thickness* for extra contact distance. Animated, deformed
   and skinned colliders work: they are read evaluated every frame.
   Closed colliders keep cloth outside (their polygons' winding says where
   outside is); open ones (a floor, a plane) keep it on the side it came
   from.
   Cloths of the same material are solved together, so they collide with
   each other; cloths of different materials and soft bodies collide
   through each other's surfaces.
4. Optional pins: in Vertex mode select points of one cloth and click
   **Pin Selected** (weight map `nedo_pin`). Pinned points follow the
   cloth item's transform (on a soft body, the cage around them does).
   2-point polygons (lines) in a cloth are sewing lines that pull their
   ends together (*Sewing Stiffness*).
5. Set *Substeps*, *Iterations* and the range (*Use Scene Range* or
   *Start/End Frame*), then **Bake**. Each cloth gets a **NeDO Cache**
   step on its Mesh Stack that plays the cache (between frames it blends).
   The caches go to the project's cache folder (`NeDO/<scene>/`), or to
   `~/.cache/Operandi/NeDO/<scene>/` without a project. **Clear Bake**
   removes the steps.

Units are metres, Y is up, as the network was trained.

## Tests

```sh
python3 kits/nedo/tests/test_nedo.py        # colliders, cache, triangles
NEDO_WEIGHTS=/path/weights.npz python3 kits/nedo/tests/test_nedo.py      # + simulations
NEDO_WEIGHTS=/path/weights.npz python3 kits/nedo/tests/test_commands.py  # + the commands
```

`NEDO_NATIVE=0` forces the NumPy solver. `test_commands.py` runs the
kit's commands against a stand-in for the `operandi` module;
`crates/operandi-core/tests/kit_nedo.rs` checks the manifest.

## Not yet

- Rigid bodies and joints, deformable-body colliders, pressure, Pin To
  Target, wind and tearing settings are in the solver or the Modo kit but
  not in this kit.
- No live play, no grab tool (kits can't add interactive tools), no
  progress or cancel during a bake: Operandi waits until it is done.
