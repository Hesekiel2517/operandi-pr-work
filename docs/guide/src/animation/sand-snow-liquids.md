<!-- Operandi User Guide: Sand, snow, soil and liquids (physics stages 8 and 10). Provisional names and defaults: PHYS-Q20. -->
<!-- requires-feature: physics -->
# Sand, snow, soil and liquids

A closed mesh can become a body of **material** that the physics solver fills with grains or liquid. Use it for a sandcastle that collapses, snow that drops off a roof, a pile of earth, mud that oozes, or a block of water that splashes into a tank.

The mesh only says where the material starts. At the solver's start frame its inside fills with thousands of small points. From then on they fall, pile, flow and bounce off the rigid bodies, and the mesh shows those points instead of its polygons.

Material bodies belong to a Dynamics Solver, like [rigid bodies](rigid-body-physics.md), [particles](particles.md) and [cloth](cloth.md). The solver simulates, caches and saves them with everything else.

## Make a mesh sand, snow, soil or liquid

1. Model the starting shape as a **closed** mesh, for example a cube or a sphere.
2. Select it and choose one of these from **Animate > Dynamics**:
   - **Make Sand** for dry sand that piles at an angle.
   - **Make Snow** for snow that packs and breaks into clumps.
   - **Make Soil** for damp earth that holds together.
   - **Make Slurry** for a thick liquid such as mud or honey.
   - **Make Liquid** for water that keeps its volume and splashes.

   The scene gets a Dynamics Solver if it has none, and the mesh gets a **Material Body** tab.
3. Make the things it should land on **Colliders**, or Dynamic bodies.
4. Play, or click **Simulate**.

Before the start frame you see your mesh. After it you see one point per grain, and the mesh itself doesn't change. To change the type later, pick another type on the tab or choose another Make command.

## Grains you can see

The simulated points carry the same maps as [particles](particles.md), so a **Replicator** can put a pebble, a sand grain or a droplet on every point. Use a small prototype and keep the count in mind: a 1 m cube of sand at the default resolution is 8,000 grains.

## The domain

Material moves inside a box called the **domain**. The box's sides are walls, so a liquid sloshes against them like the sides of a tank. With **Automatic** on, the box is the mesh's bounds grown by **Margin** on every side (1 m by default), and it reaches down to the highest Collider or Kinematic body under the material, so the material falls onto the ground rather than stopping on the box's floor. A flat ground plane made a Collider works. Turn Automatic off to type the box's corners. A bigger box costs memory and time even where it is empty, so keep it close to where the material goes.

For Liquid, **Open Top** lets liquid that leaves through the box's top disappear instead of hitting a lid.

## The Material Body tab

**Material**
- **Enable**: off leaves the mesh as it is.
- **Solver**: the Dynamics Solver it belongs to.
- **Type**: Sand, Snow, Soil, Slurry or Liquid. The type picks how the material behaves (its material law); the numbers that tune it are under Material Values.
- **Preset**: fills in the type and every material value for a common material, as a starting point. It shows the preset's name while the values match it, and **Custom** once you change one.
- **Resolution**: the distance between grains, or the voxel size for Liquid. Smaller is finer and much slower: half the distance makes eight times the points.
- **Start Velocity**: how fast the material moves at the start, in m/s.
- **Gravity Scale**.

**Domain**: Automatic, Margin, or Min and Max.

**Material Values**. Rows the type doesn't use are greyed, and hovering tells you why. Until you change a value, the row shows the type's own.
- **Density** (all but Liquid): mass per cubic metre, in kg/m³.
- **Stiffness** (sand, snow, soil): Young's modulus in Pa, how hard the material springs back. Stiffer material takes more small steps per frame, so it simulates more slowly.
- **Poisson's Ratio** (sand, snow, soil): how much it bulges sideways when squeezed, from 0 to 0.49.
- **Friction Angle** (sand and soil): how steep a pile can stand, in degrees.
- **Cohesion** (soil): how much it holds together, in Pa.
- **Critical Compression** and **Critical Stretch** (snow): how far snow can be squeezed or pulled, as a share of its size, before it packs or breaks for good. Smaller values make it crumble sooner.
- **Hardening** (snow): how much harder snow gets where it was packed. Low values make it mushy, high values make it hold its clumps.
- **Bulk Modulus** (slurry): how hard it resists being squeezed, in Pa. Higher keeps its volume better and simulates more slowly.
- **Viscosity** (slurry): how thick it is, in Pa·s.

**Behaviour**. Rows that don't apply to the type are greyed, and hovering tells you why.
- **Collide**: rigid bodies push the material aside. They aren't pushed back yet.
- **Friction**: against walls and bodies.
- **Splashiness**, **Sticky Walls** (Liquid): 1 is lively and splashy, 0 calm. Sticky walls make the liquid cling to bodies instead of sliding along them.

### Presets

| Type | Presets |
|---|---|
| Sand | Dry Sand, Gravel, Fine Sand |
| Snow | Packed Snow, Powder Snow, Wet Snow, Crusty Snow |
| Soil | Damp Soil, Wet Sand, Clay |
| Slurry | Slurry, Mud, Honey |
| Liquid | Water |

The first preset of each type holds the type's own values. Changing the type alone keeps values you set yourself and uses the new type's own values for the rest.

**Remove Material** takes the material off and leaves the mesh.

## Scripts

`operandi.physics.continuum.make type:sand` (or snow, soil, slurry, liquid), `operandi.physics.continuum.set attr:<setting> value:<v>` and `operandi.physics.continuum.remove`. `attr:preset value:wetSnow` applies a preset; `poissonRatio`, `criticalCompression`, `criticalStretch`, `hardening` and `bulkModulus` take `value:own` to go back to the type's own value. `operandi.physics.query` lists the material bodies under `continua`.

## Good to know

- Sand, snow, soil and slurry run on a material-point solver (MLS-MPM). Liquid runs on a FLIP solver. Both run on the CPU and give the same result every time.
- Material doesn't push rigid bodies, and it doesn't mix with cloth or with other material bodies yet.
- There is no liquid surface mesh yet. Liquid shows as points; use a Replicator with small spheres for now.
- Names, defaults and ranges are Operandi's own and may still change.
