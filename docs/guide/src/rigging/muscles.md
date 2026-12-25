<!-- help-ids: operandi.muscle.add, operandi.muscle.attach, operandi.muscle.setRest, operandi.muscle.addArmMuscles, operandi.muscle.addBodyMuscles, operandi.muscle.mirror, operandi.muscle.query, operandi.muscle.item, operandi.musclePush.item ; template: tool ; since: 0.1.0 -->
# Muscles

A **Muscle** is a capsule stretched between two items that gets shorter and fatter as they come together, and pushes the skin over it out as it does. Bend an arm and the bicep bulges; stop it suddenly and the bicep wobbles and settles.

A muscle is an ordinary mesh item. Its shape comes from a **Muscle** step in its Mesh Stack, so you move, hide, parent, undo and save it like any other mesh.

## How to use

### Add a muscle by hand

1. Select the item the muscle starts at, then the item it ends at. Any two items work: joints, locators, meshes. For a bicep, pick something on the upper arm, then something on the forearm, so the two come together when the elbow bends.
2. Open the **Setup** toolset's **Rig** tab and click **Add Muscle** (or choose **Muscle** under **Deformers** in the Items list's **Add Item**).
3. A new **Muscle** item appears between the two. In the 3D view it draws as wire, so it never hides the skin. New muscles get a red wire so they stand out; change it under **Display ▸ Draw Options ▸ Wireframe Color**.
4. Select the muscle, then the skinned mesh, and click **Attach Muscles**. The mesh gets a **Muscle Push** step right after its skin step.
5. Pose the joints. The muscle fattens as its ends come together, and the skin near it rides out with it.

With nothing selected, **Add Muscle** makes two locators 30 cm apart and puts the muscle between them. Parent the locators wherever you need the muscle's ends.

### Add arm muscles to an Auto Rig

1. Build the rig's skeleton and bind your character to it (see [Auto Rig](auto-rig.md)).
2. Click **Add Arm Muscles**.
3. Each arm gets a **Bicep** in front and a **Tricep** behind, mirrored left and right, in a **Muscles** group under the rig. Every mesh bound to the rig is attached to them.

It is one undo step. Clicking it again adds nothing, but attaches any mesh you have bound since.

### Add the whole body's muscles

1. Build the rig's skeleton and bind your character to it.
2. Click **Add Body Muscles**.
3. Each side gets fifteen muscles. On the limbs: **Bicep**, **Tricep**, **Forearm_Top**, **Forearm_Under**, **Thigh_Front**, **Thigh_Back** and **Calf**. On the body: **Pectoral**, **Deltoid** (over the shoulder), **Trapezius** (neck to shoulder), **Lat** (back to under the arm), **Glute**, **Abs**, **Neck** (breastbone to behind the ear) and **Jaw** (cheekbone to jaw). They sit a little off the bones, are sized to the rig's height, and mirror left and right. They go in the same **Muscles** group, and every mesh bound to the rig is attached to them.

**Add Body Muscles** only adds what is missing. If you ran **Add Arm Muscles** first, added the body muscles before the shoulder, back, neck and jaw ones existed, or reshaped a bicep by hand, those muscles are left exactly as they are and only the new ones are added. It is one undo step.

Muscles made by **Add Arm Muscles** and **Add Body Muscles** have **Collide** on, so neighbours like the bicep and the pectoral flatten against each other instead of passing through.

The muscles are placed from the skeleton, not from your character's shape, so check them against the skin: move a muscle's **Start** and **End** anchors (the small locators under the joints) and change its **Radius** until it sits just under the surface.

### Mirror a muscle

1. Get a muscle right on one side.
2. Select it and click **Mirror Muscle**.
3. Its twin on the other side is made with the same settings, between the mirrored **Start** and **End**. If the twin is already there, it is brought up to date instead, anchors and all.

The twin is the muscle with the same name and the other side's ending: **Bicep_L** mirrors to **Bicep_R**. A muscle with no side in its name gets a twin called "*name* Mirror". On a rig the mirror is the rig's own middle; anywhere else it is the world's X = 0. Ends that are rig joints use the matching joint on the other side, and a joint on the middle is shared by both. A new twin pushes the same meshes as the original. It is one undo step.

## Properties

Select a muscle and its settings are in Properties. They are the same settings you see when you pick its Muscle step in the Mesh Stack.

### Muscle

| Name | What it does | Default |
|---|---|---|
| **Start**, **End** | The two items the muscle runs between. | The items you picked |
| **Radius** | How fat the middle is at rest. | 35 mm |
| **End Radius** | How fat the ends are, as a share of **Radius**. | 35% |
| **Sides**, **Segments** | How many points go around the muscle and how many slices run along it. | 12, 12 |
| **Offset Start**, **Offset End** | How far in from each end item the muscle starts and stops, as a share of the line. Use them to start a muscle partway down a bone. | 0%, 0% |
| **Rest Length** | The distance between **Start** and **End** at which the muscle has its rest shape. Measured when you add the muscle. | Measured |
| **Bulge** | How much the muscle fattens as it shortens. At 100% it keeps its volume; at 0% it never changes thickness. It can hold keys: it is the muscle item's `muscleBulge` channel. | 100% |
| **Tension** | Extra fatness on top, for a flex with no joint moving. It can hold keys: it is the muscle item's `muscleTension` channel. Click the status light beside it to key it in place. | 0% |
| **Jiggle** | How much the fatness lags, overshoots and settles when the muscle changes length quickly. | 0% |
| **Stiffness** | How fast the jiggle wobbles. | 50% |
| **Damping** | How soon the jiggle settles. | 30% |
| **Show in Renders** | Muscles stay out of renders unless this is on. | Off |
| **Peak** | Where along the muscle it is fattest, from **Start** (0%) to **End** (100%). Set a bicep to about 60% to put its peak nearer the elbow. The skin swells most over the peak too. 10% to 90%. | 50% |
| **Collide** | Flattens the muscle against any other muscle with **Collide** on where the two overlap, meeting about halfway. Where colliding muscles push the same bit of skin, it is pushed once, by the strongest, not by all of them added up. | Off (on for Auto Rig muscles) |
| **Set Rest** | Measures **Rest Length** again from where **Start** and **End** are now. | |

### Muscle Push

| Name | What it does | Default |
|---|---|---|
| **Muscles** | The muscles that push this mesh. **Attach Muscles** fills the list. | |
| **Reach** | How far past a muscle's surface its push fades to nothing. | 30 mm |
| **Strength** | Scales the whole push. | 100% |
| **Weight Map** | A weight map that limits the push to its points. Empty means every point. | Empty |

## Tips

- A muscle only bulges if its ends get closer. Two joints at either end of one bone never do, so end a bicep on the forearm, not at the elbow.
- **Muscle Push** stores no binding: it looks at the muscles afresh every time, so you can keep modeling the skin mesh without rebinding anything.
- Jiggle is worked out from the half second before the frame you are on, every time. Play, scrub or jump straight to frame 37: frame 37 always looks the same, and so does its render.
- With playback stopped, a muscle with **Jiggle** also wobbles in the 3D view while you drag one of its ends, or a joint that moves one, and settles about half a second after you let go. That wobble is only for looking at: it is never saved or rendered, and it doesn't happen in Setup mode.
- Otherwise, with nothing animated, **Jiggle** does nothing. Muscles need something to react to, like the rest of us.
- **Mirror Muscle** works from the setup pose, so you can run it on any frame.
- **Collide** is worked out afresh on every frame from where the muscles are, so it never builds up or drifts, and frame 37 still always looks the same.
- For flesh that is simulated, add the muscles as bones of a solid body instead of using **Muscle Push**: the muscles then push the volume from inside and the flesh wobbles on its own (see [Cloth: Follow the animation](../animation/cloth.md#follow-the-animation-jiggle)).
- Muscles without **Collide** that overlap simply pass through each other, and their pushes on the skin add up. That is sometimes what you want, for a deliberately big swell.
- A red note on the **Muscle** row means it has no **Start** or **End**, or the two sit in the same place.

## Related

- [Auto Rig](auto-rig.md)
- [Python scripting](../scripting/python.md): every button here is a command (`operandi.muscle.*`), and `operandi.muscle.query` reads each muscle's length and fatness.
