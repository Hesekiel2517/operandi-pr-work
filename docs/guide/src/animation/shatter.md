<!-- Operandi User Guide: Shatter (physics stage 8, fracture). Provisional names: PHYS-Q18. -->
# Shatter

**Shatter** breaks a closed mesh into pieces that hold together until something hits them hard enough: a vase that bursts on the floor, a wall a ball smashes through, a column that cracks where it is struck.

The pieces are made before the simulation (like most fracture tools do): they fill the mesh exactly, and every two pieces that touch are **glued**. The glue breaks when the force on it passes its **Break Force**, so the pieces come apart where the hit is hardest.

Shatter is part of [rigid-body physics](rigid-body-physics.md): the pieces are ordinary Dynamic bodies and the glue is ordinary Fixed [Dynamics Constraints](rigid-body-physics.md).

## Shatter a mesh

1. Model or pick a **closed** mesh (one that holds a volume, like a box, a sphere or a vase with thickness).
2. Select it and choose **Animate > Dynamics > Shatter**. For small pieces around one spot choose **Shatter (Impact)** instead.
3. Make the ground a **Collider**, and play or click **Simulate**.

You get a group named after the mesh with one mesh item per piece (each a Dynamic body), and inside it a **Bonds** group with the glue. Your mesh is hidden, not deleted: Undo, or delete the group and show the mesh again, to start over.

## Settings

The menu entries use the defaults. For other settings run the command with arguments, for example `operandi.physics.shatter pieces:60 pattern:impact breakForce:2000`:

| Setting | What it does | Default |
|---|---|---|
| **pieces** | How many pieces, 2 to 500. A concave mesh can give a few more: a piece that falls apart into separate bits becomes one piece per bit. | 20 |
| **seed** | Another number gives another set of pieces; the same number always gives the same pieces. | 1 |
| **pattern** | **uniform**: pieces of about one size. **impact**: small pieces close to the impact point, large ones away from it. | uniform |
| **impact** | Where the impact pattern crowds its pieces, in world space. | the mesh's middle |
| **glue** | Glue neighbouring pieces. Off, the pieces fall apart at once. | on |
| **breakForce** | How hard the glue holds, in newtons; **none** never breaks. | 500 |
| **minVolume** | Pieces smaller than this share of the mesh's volume are left out. | 0.0001 |

After shattering, each glue constraint has its own **Break Force** on its tab, so you can make some parts stronger than others: select the glue constraints there and change them together.

## Materials

The faces a cut makes get the material tag **Shatter Inside**, so you can give the inside its own look in the Shader Tree. The outside keeps its materials. Pieces are made of triangles, and UV maps aren't carried over to the pieces yet.

## Good to know

- Heavier pieces need stronger glue: at the default density a 1 m block weighs a tonne, so glue that should survive a drop needs tens of thousands of newtons. The default breaks on almost any landing.
- Each glue is its own constraint item, so very many pieces make a long item list; keep to a few hundred pieces.
- The pieces don't break further once they are free.

## Related

- [Rigid-body physics](rigid-body-physics.md)
- [Cloth](cloth.md)
