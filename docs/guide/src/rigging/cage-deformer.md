<!-- help-ids: operandi.cage.add, operandi.cage.bind, operandi.cage.query ; template: tool ; since: 0.1.2 -->
# Cage Deformer

The **Cage Deformer** lets any mesh item act as a cage around another mesh: move, scale or reshape the cage and the mesh inside follows smoothly.

Use it to shape a dense mesh with a handful of points, or to rig a high-poly character through a low-poly cage: bind the cage to the skeleton, and the cage carries the detailed mesh with it.

## How to use

### Add a cage

1. Model a closed mesh around the mesh you want to deform, in its own item. A rough box or a low-poly version of the shape is enough.
2. Select the cage, then the mesh to deform last.
3. Run `operandi.cage.add` from the command line, or add **Cage Deformer** from the mesh's Mesh Stack (**Add Operator ▸ Deformers**), pick the **Cage** and click **Bind**.

The mesh doesn't move when you bind: the cage's shape at that moment becomes its rest shape. It is one undo step.

### Shape the mesh

- Move, turn or scale the cage item: the mesh goes with it exactly.
- Edit the cage's points: the mesh bends smoothly between them, most near the points you move.
- Key the cage, put Mesh Stack steps on it, or bind it to a skeleton: the mesh follows every frame.

### Rebind

Click **Rebind** in the step's **Binding** section after you change the cage's points on purpose (to fit the mesh better) or change the mesh below the step. The mesh stays where it is and follows the cage's moves from there.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Cage** | The mesh item that deforms this mesh. | (none) |
| **Strength** | How much of the cage's move the mesh takes. | 100% |
| **Bound** | How many cage points the binding holds, or Not bound. | Not bound |

## Tips

- Bind a skinned cage in **Setup**, so its rest shape is the setup pose.
- The cage works best closed, with its polygons all facing the same way. Points outside the cage still follow, more loosely.
- Each point listens to every cage point, a little to far ones and a lot to near ones. That keeps the shape smooth; for a sharp, local change, add cage points near it.
- If the cage gains or loses points, the step's row asks for a **Rebind** and the mesh passes through unchanged until you do.
- Deleting the cage leaves the mesh as it is below the step; undo brings the cage back.
- Scripts and the test bridge use `operandi.cage.add item:<mesh> cage:<cage>`, `operandi.cage.bind item:<mesh>` and `operandi.cage.query`.

## Related

- [Skin influences](skin-influences.md)
- [Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md)
