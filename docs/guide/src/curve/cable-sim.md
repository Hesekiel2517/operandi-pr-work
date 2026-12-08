<!-- help-ids: cable.sim, cable.simulate, Cable Sim ; template: tool ; since: 0.1.2 -->
# Cable Sim

Cable Sim is a Mesh Stack operation for cable physics. You draw a cable as a curve with its ends inside the clamps or connectors they belong to. **Simulate** pins each end to its part, lets gravity pull the cable, makes it collide with the other meshes in the scene, and follows the parts' animation from **Start Frame** to **End Frame**. The result (the bake) is saved with the scene. After that the operation only plays it back, so you can scrub the timeline freely. Put [Cable Geometry](cable-geometry.md) on top to turn the simulated lines into cable meshes.

## How to use

1. Go to a frame where the cable lies relaxed. This frame is your **Rest Frame**.
2. Draw the cable as one or more curves in a mesh item of its own. Let both ends run **into** the geometry of the clamp or connector they belong to. The curve itself must not pass through any other geometry.
3. Select the mesh and choose Add Operator > Curves > **Cable Sim** in the Mesh Stack.
4. Set **Start Frame**, **End Frame**, **Rest Frame**, **Radius** and a **Material Preset**.
5. Press **Simulate** in the operation's **Bake** section. The log there lists every cable end with the part it is pinned to (`Pin: end -> <part>`), or says that the end stays free.
6. Scrub the timeline. With **Input** set to **Timeline**, the cable follows the scene time without any keys.

**Check Pins** reads the scene the same way Simulate does and reports the pin assignment, without baking. Use it before a long bake. Simulate is one undo step. Scripts run it as `cable.simulate`.

## Pins and colliders

Pins are found automatically. Small parts come first, so a clamp wins over the housing around it. After that, the distance to a part's surface decides, within **Pin Tolerance**. You can also choose the parts yourself in **Pin Items** and **Colliders**. Locators can be pin items too, for example in an assembly animation. With both lists empty, every other mesh that is shown counts.

Every collider is rigid; open shells are fine. **Collide** switches collision off, and **Collision Offset** adds a gap. A pinned end ignores contact with its own part.

## Branched cables

To build a sheath with wires, draw the sheath as one curve. Then draw every wire as its own curve, starting at an end point of the sheath and running into its clamp. A curve end can also attach to the middle of another curve; that curve is split there. The log says how many junctions it found.

## Maps on the drawn curves

| Map | Type | Meaning |
|---|---|---|
| `cable_radius` | Weight | Radius per curve, in millimetres. Curves without it use **Radius**. |
| `cable_stiffness` | Weight | Stiffness factor per curve (100% = 1). Bending stiffness grows with the fourth power of the radius, so this lets a thick sheath stay as soft as its wires. |
| `cable_goal` | Relative morph | The **Goal**: where the cable should fold. See below. |

## Goal

A cable that can fold two ways (up or down around a hinge) picks one by chance. A relative morph `cable_goal` on the drawn curves tells it which: move the curve's points in the morph to where the cable should go. Simulate then adds soft springs that pull the cable towards the drawn shape plus that offset, strongest at the end of the range farther from the Rest Frame and fading out over **Goal Fade** of the range towards the other end. The offset travels with the pins, so you draw it in the Rest Frame's pose.

- **Hint** pulls the cable into the fold, then lets go in ten steps before anything is stored: the cable stays in that fold by physics alone.
- **Hold** keeps the springs on while baking.
- **Off** ignores the morph.

## Driver

Normally the samples are spread evenly over time. Pick a **Driver Item** and type one of its keyable channels into **Driver Channel** (for example `rot.Y` of a lid or `pos.Z` of a slider), and Simulate spreads the samples evenly over that channel's value instead. It writes the channel's value at the Start and End Frame into **Driver at Start** and **Driver at End**. The channel must rise or fall the whole way between the two frames; otherwise Simulate says where it turns and suggests the longest range that works. Angles are in radians.

With **Input** set to **Driver**, the cable plays back from the channel's current value instead of the time: progress is (value − Driver at Start) / (Driver at End − Driver at Start). So a cable follows the lid when it's posed by hand or by a rig, at any frame.

## Output

The drawn curves are replaced by one line per cable piece. **Output Type** and **Output Detail** change them at once, without a new bake. The operation writes the weight map `cable_sim_radius`, in millimetres, for Cable Geometry. It also writes the colour map `cable_normal`, the simulated material frame, so that prints stay put when a plug rolls. Colour maps of each drawn curve are passed on to its cable. **Growth** trims the played cable by arc length, so cables can grow without a new bake.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Input** | **Timeline**: plays at the scene time. **Progress**: plays at **Progress**, from Start Frame (0%) to End Frame (100%). **Driver**: plays at the driver channel's value. | Timeline |
| **Progress** | Where to play with **Input** set to **Progress**. | 100% |
| **Driver at Start** / **Driver at End** | The driver's value at the Start and End Frame; Simulate writes them, you can set them by hand. | 0 / 1 |
| **Before Start** / **After End** | Outside the baked range: **Hold** the first or last sample, **Loop**, or **Ping-Pong**. | Hold |
| **Growth** | How much of the cable is shown, from its root. | 100% |
| **Growth Min Tip** | No visible piece gets shorter than this. | 0 mm |
| **Output Type** | **Polyline**, **Curve** or **B-Spline**. | Curve |
| **Output Detail** | Points per segment; the shape doesn't change. | 1 |
| **Radius Map** / **Normal Map** / **Colour Maps** | Write `cable_sim_radius` and `cable_normal`, and pass on colour maps. | On |
| **Start Frame** / **End Frame** | The baked range. | 0 / 24 |
| **Rest Frame** | The frame the cable is drawn in. It must lie in the range. | 0 |
| **Samples** | Poses baked over the range; playback blends between them. | 100 |
| **Forward Pass** | On: settles at the Rest Frame, goes back to the Start Frame, then bakes the whole range forward. Off: bakes from the Rest Frame to both sides, which is faster when the Rest Frame is at an end. | On |
| **Material Preset** | **Silicone**, **Sheathed Soft**, **Single Strand** or **Sheathed Stiff**. | Sheathed Soft |
| **Radius** | The real cable radius, usually 1 to 5 mm. It sets stiffness, mass, segment count and collision distance. | 3 mm |
| **Stiffness** | Multiplies the preset's stiffness. | 100% |
| **Rest Shape** | 100%: the drawn shape is relaxed. 0%: a straight cable. | 100% |
| **Sim Radius Scale** | Bakes with a thicker cable (far fewer particles and collision points). The output keeps the real radius. | 100% |
| **Pin Tolerance** | How close an end must be to a part's surface to be pinned to it. | 1 mm |
| **Pin Items** / **Colliders** | The parts to pin to and collide with; empty means automatic. | Empty |
| **Collide** | Collision with the colliders. | On |
| **Collision Offset** | An extra gap to the colliders. | 0.2 mm |
| **Quality** | **Normal** is about four times faster than **Fine** on thin cables. | Normal |
| **Driver Item** / **Driver Channel** | The channel that spreads the samples and drives **Input Driver**. | None |
| **Goal** | **Off**, **Hint** or **Hold**; see Goal above. | Hint |
| **Goal Strength** | How hard the springs pull. At 100%, an offset of one radius pulls with ten times a particle's weight. | 50% |
| **Goal Fade** | The part of the range over which the springs fade out. | 50% |

## Tips

- Enter the real radius. A too small radius makes the bake slow.
- Unbranched cables use a fast solver. Branched cables use a slower one whose cost grows quickly with the segment count; raise **Sim Radius Scale** for long branched harnesses.
- Simulate again after changing the curves, the bake settings or the scene's animation. If the number of curves changed since the bake, the operation says so.
- Simulate runs in the background with a progress bar. **Stop** ends it; the previous bake stays. The new bake is taken in when the operation's properties are shown.
- Not included: friction (experimental in the original kit and switched off there) and cable-to-cable collision.

## Related

- [Cable Geometry](cable-geometry.md)
- [Cable Grow](cable-grow.md)
- [Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md)
