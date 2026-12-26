<!-- help-ids: Element Move, ElementMove, Tweak ; template: tool ; since: 0.1.0 -->
# Element Move

**Element Move** drags a single point, edge or polygon, whatever is under the pointer; **Range** spreads the move to its neighbours.

![One polygon of a sphere dragged out with Element Move](../images/element-move.png)

## How to use

1. Select what you want to change, or nothing to work on the whole mesh. With a
   selection, only the selected points move, also within **Range**.
2. Click **Element Move** in the **Move Tools** section of the **Deform** tool tab (key **T**).
3. Rest the pointer on a point, edge or polygon: it lights up.
4. Drag it. Each drag is one undo step, and the selection is left as it was.
5. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

Right-drag in the view to change **Range**.

In a UV view, a component selection limits what you can grab and where
**Range** can spread the move. Shared UV corners stay joined with **Tear Off** off.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Mode** | What a drag grabs: **Auto** (whatever is nearest), **Auto Center**, **Vertex**, **Edge**, **Edge Center**, **Polygon** or **Polygon Center**. | Auto |
| **Range** | How far the move spreads to nearby points; 0 moves only the element. | 0 m |
| **Connected Elements** | Which nearby points the range reaches: **Ignore** (any within range), **Use Connectivity**, **Rigid Connections** (the whole piece moves as one) or **Edge Loops**. | Ignore |
| **Always Raycast** | On, only what faces you can be grabbed. Off, **Wireframe** views let you grab points and edges on the far side too (see below). | On |
| **Shape**, **In**, **Out** | How the move fades over **Range**. | Linear |
| **Slip UVs** | Moved points take the UVs the surface had where they land, so the texture stays put. | Off |

## Grabbing the far side

Turn **Always Raycast** off and use a **Wireframe** view:

- The closest point or edge under the pointer is grabbed, near or far.
  Elements that line up exactly are grabbed together.
- Mode **Vertex** grabs every point within reach.
- Mode **Polygon** grabs every polygon that meets at the point or edge under
  the pointer. The middle of a polygon grabs nothing.
- Everything that will move lights up first.

**Preferences > Input > Selection > Polygon Selection** has a say too: **Frontface
only** and **Always Raycast** there keep the far side out of reach, and **No
Raycast** opens it in solid views as well.

## Related

- [Deform tab](index.md): what the Deform tools have in common
- [Selection modes](../selection/selection-modes.md)
