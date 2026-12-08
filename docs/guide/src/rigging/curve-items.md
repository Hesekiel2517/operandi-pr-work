<!-- help-ids: operandi.curveDeformer.setCurve, operandi.curveDeformer.clearCurve, operandi.curveDeformer.query ; template: tool ; since: 0.1.2 -->
# Curve Item

The **Spline Deformer**, **Bezier Deformer** and **Curve Constraint** steps can follow a curve that lives in another item, not only one of the mesh's own curves. Use it to run a tentacle, a cable or a spine along a path you animate or rig on its own.

The curve is read where its item sits in the scene and as its own Mesh Stack shapes it, so moving, keying, skinning or deforming the curve item moves the mesh with it on every frame.

## How to use

1. Draw a curve in its own mesh item (for example with the Curves tools in a new mesh).
2. Select the mesh to bend and add a **Spline Deformer** (or **Bezier Deformer**, or **Curve Constraint**) step in its Mesh Stack.
3. In the step's Properties, pick the curve's item in **Curve Item**.
4. Set **Curve Index** if that item holds more than one curve (it counts that item's curves from 0).

Setting **Curve Item** back to **(none)** follows the mesh's own curves again. Each change is one undo step.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Curve Item** | The mesh item whose curve the step follows. **(none)** uses the mesh's own curves. | (none) |
| **Curve Index** | Which curve, counting from 0: of the Curve Item when one is picked, else of the mesh itself. | 0 |

## Tips

- With a Curve Item, every point of the mesh moves, its own curves too. Without one, the mesh's own curve points stay put, so the curve you bend along doesn't bend itself.
- The **Bezier Deformer** only counts Bezier curves, in the Curve Item as in the mesh.
- If the Curve Item is deleted, the step's row says so and the mesh passes through unchanged; **Curve Item** shows **(missing item)**. Undo the delete, or pick another item.
- Scripts and the test bridge set it with `operandi.curveDeformer.setCurve deformer:op:<item>:<op> curve:<id>`, clear it with `operandi.curveDeformer.clearCurve`, and read every curve step with `operandi.curveDeformer.query`.

## Related

- [Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md)
- [Skin influences](skin-influences.md)
