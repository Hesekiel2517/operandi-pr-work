<!-- help-ids: Bend++, operandi.bendBox ; template: tool ; since: 0.1.0 -->
# Bend++

**Bend++** bends the selection inside a box that fits itself round it. Every part of the bend has its own handle.

Bend++ is a trial. It sits beside [Bend](bend.md), which works as before.

## How to use

1. Select what you want to change, or nothing to work on the whole mesh.
2. Click **Bend++** in the **Rotate Tools** section of the **Deform** tool tab, right below **Bend**. The box and its handles show at once.
3. Drag the handles:
   - **The ball** past the end of the box: drag it the way you want it to lean. This is **Strength**.
   - **The ring** round the end that stays put: drag it to turn the way it bends. This is **Direction**; the arrow in the ring shows it.
   - **The squares** on the two ends: drag them along the box to set where the bend starts and stops.
4. Or drag left or right anywhere away from the handles to bend.
5. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

Hold **Ctrl** on the ball or the ring to turn in steps of **Rotation Snap Angle**.

A bend is only as smooth as the mesh: give the bent part enough edge loops.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Strength** | How far the box turns from one end to the other. | 0° |
| **Direction** | The way it bends, as a turn round the box's **Axis**. | 0° |
| **Mode** | **Limited** bends the part between the box's ends and the rest follows along straight. **Within Box** bends only what is in the box; the rest stays put. **Unlimited** bends everything. | Limited |
| **Origin** | Where the bend starts, the part that stays put: **Bottom**, **Top**, **Center C-Shape** (both ends lean the same way) or **Center S-Shape** (the ends lean opposite ways). | Bottom |
| **Axis** | The side of the box that bends. | the longest side |
| **Size**, **Center** | The box's size and middle, under **Box**. | fitted |

**Fit to Selection** puts the box back round the selection. The length of the bent part stays the same however far you bend it.

A falloff works as with the other Deform tools: each point goes its share of the way.

## Related

- [Bend](bend.md)
- [Deform tab](index.md): what the Deform tools have in common
