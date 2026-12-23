# NeDO Cloth kit

Neural cloth for Operandi with **NeDO** (Neural Deformable Optimizer,
Zhou et al. 2026): a 113K-parameter network replaces the inner loop of an
implicit cloth solve, so few iterations give a stable result. The solve
runs on the CPU in the kit's Python part, with a C kernel when one was
built. Rigid bodies with joints and motors use **NeDO rigid** of
newton-neural (experimental). Where its parts come from:
[NOTICE.md](NOTICE.md).

This is the kit's first version: cloth, soft bodies and rigid bodies
against colliders and each other, baked over a frame range and played
back. See *Not yet* below.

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

**Rigid weights.** Rigid bodies need NeDO rigid's own network:
**Get Rigid Weights…** opens newton-neural's weights folder; download
`nedo_rigid.pt` and pick it under *Rigid Weights*. It is Apache-2.0 and
marked experimental by its authors; it was trained on synthetic joint
chains and on states recorded from Newton's example scenes.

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
   **Deformable Body** (ticked when you click Collider) makes a collider's
   surface give a little where cloth is trapped against it, so a body
   whose parts sink into each other doesn't crush the cloth.
4. Optional pins: in Vertex mode select points of one cloth and click
   **Pin Selected** (weight map `nedo_pin`). Pinned points follow the
   cloth item's transform (on a soft body, the cage around them does).
   2-point polygons (lines) in a cloth are sewing lines that pull their
   ends together (*Sewing Stiffness*).
   A closed cloth holds air with *Pressure* (Pa; 10,000 is a firm
   balloon) and *Pressure Volume Scale* (above 1 inflates). Closed cloths
   of one material with the same *Pressure Group* share their air.
5. **Rigid bodies (experimental).** Select closed meshes and click
   **Rigid** (with *Density* and *Friction* of the Rigid Body section).
   They fall, collide with colliders and each other, and cloth and soft
   bodies land on them.
   **Joints:** select one rigid body (joined to the world) or two meshes
   and click **Hinge**, **Slider**, **Ball**, **Weld** or **Distance**.
   With two, the parent is the one that is no rigid body (it then follows
   its own animation, so an animated mesh can carry a joint); when both
   are rigid, the one higher in the Items list is the parent (**Swap
   Parent/Child** turns it round). A locator is made at the child: move it
   to the pivot and turn it so its **Y axis** is the hinge or slide axis.
   For a distance joint the locator is the parent's anchor and the child's
   centre keeps within *Distance Min/Max*.
   *Limits* (degrees for a hinge, metres for a slider) and a *Motor* are
   taken when the joint is made, or set later on the selected locators
   with **Apply to Selected Joints**: *Position* holds *Target*, *Speed*
   turns or slides at *Speed* per second, *Oscillate* swings by
   *Amplitude* around *Target* every *Period* seconds. Stiffness and
   damping are automatic unless set.
   Rigid bodies step at *Steps per Second* (240, as the network was
   trained at 120 to 240) with *Iterations* (10) each.
6. Set *Substeps*, *Iterations* and the range (*Use Scene Range* or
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
NEDO_RIGID_WEIGHTS=/path/nedo_rigid.pt python3 kits/nedo/tests/test_rigid.py  # rigid bodies
```

Without weights, `test_rigid.py` still checks the rigid inputs, history,
mass and joint forces, partly against tensors recorded by newton-neural's
own tests (`tests/reference/`).

`NEDO_NATIVE=0` forces the NumPy solver. `test_commands.py` runs the
kit's commands against a stand-in for the `operandi` module;
`crates/operandi-core/tests/kit_nedo.rs` checks the manifest.

## Panel extras

- **Pin To Target / Clear Target** (Setup): select the cloth and a mesh;
  the cloth's pins follow that mesh's animation and deformation.
- **Wind and Tearing**: wind strength and direction, plasticity (yield and
  rate) and tearing (stretch at which a triangle tears).
- **Contact**: contact radius and stiffness, self contact radius, query
  radius, damping.
- **Save / Load Settings** (Bake): the panel's values are kept on the
  scene's NeDO items (tag `NEDO_SETTINGS`); Bake saves them, and opening
  the panel in a scene loads them.
- **Demo**: seven scenes to try (drape, tablecloth, flag in the wind, soft
  ball, balloon, pendulum on a hinge, cloth on a box stack).

## Not yet

- Keyed motor channels, and cloth that pushes rigid bodies back (rigid
  bodies are moving colliders to cloth and soft bodies, not the other way
  round), are in the Modo kit but not in this kit.
- Torn polygons drop out whole: the cache leaves out every polygon with a
  torn triangle from the frame it tore at; points aren't split, so a tear
  doesn't open new free edges for collision.
- No live play, no grab tool (kits can't add interactive tools), no
  progress or cancel during a bake: Operandi waits until it is done.
