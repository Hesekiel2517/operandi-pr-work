<!-- help-ids: qk.screws ; template: tool ; since: 0.1.0 -->
# Screw

**Screw** is a Mesh Stack step that builds a screw, hex nut, washer or hex standoff with a real ISO metric thread, as one closed body.

## How to use

1. Select the mesh in the **Items list** and open its **Mesh Stack**.
2. Choose **Screw** under **Create > Primitives** in the stack's **Add Operator** list.
3. Pick the **Part**, **Thread**, **Head** and **End**, and set the **Nominal Length**.
4. Change any value later: the step rebuilds the part from its values.

The part stands on the Y axis. With **Pivot** set to **Seat**, the underside of the head sits at Y = 0 and the thread points down.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Part** | Screw, Hex Nut (ISO 4032), Washer (ISO 7089), Hex Standoff (Female/Female) or Large Washer (ISO 7093). | Screw |
| **Thread** | The size: M1 to M12, M2.5, and the sheet metal sizes ST2.9 to ST4.8. | M3 |
| **Head** | 19 head shapes, each with its norm: Torx, Polydrive, slotted, hex head, hex socket, Phillips, countersunk, knurled thumb screw, set screw and threaded pin. | Torx Flange Screw |
| **Serrated** | A serrated bearing surface under the head, on heads that have one. | Off |
| **End** | Cone Point, Point, Chamfer, Dog Point or Cup Point. | Cone Point |
| **Nominal Length** | From the underside of the head to the tip. Countersunk heads count the head too, and set screws are measured end to end. A standoff uses it as its length. | 10 mm |
| **Norm Check** | **Off**, **Check and Warn** (a note when the length or end isn't one the norm lists), or **Snap to Preferred Length**. | Check and Warn |
| **Surface** | A finish preset. It names the polygons' material and gives the strength class for the marking. | Stainless Steel A2 |
| **Material Tag** | A material name of your own, used instead of the preset's. | empty |
| **Pivot** | What sits at Y = 0: the **Tip**, the **Seat** or the **Top of Head**. | Seat |
| **Resolution** | **Low**, **Medium** or **High**: 24, 48 or 96 steps per turn of the thread. | Medium |
| **Subdivision** | **Off (Polygons)**, **Subdivision** or **Catmull-Clark**. With either subdivision type, the part gets support edges at every hard edge so it keeps its shape when subdivided. | Off (Polygons) |
| **Head Marking** | Raised lettering on the head: **None**, **Strength Class**, **Maker's Mark** or both. | None |
| **Strength Class** | Text instead of the surface's class (for example 10.9). | empty |
| **Maker's Mark** | Text for the maker's mark. Empty gives "QK". | empty |
| **Position**, **Rotation** | Where the part sits in the mesh. Rotation turns Z first, then X, then Y. | 0 |
| **Replace Input** | Throws away the mesh below the step, so only the part is left. | Off |

The step's row in the stack shows the part's designation, for example "ISO 7380-2 · M3 × 10 · Torx Flange Screw · Cone Point · overall 12.48 mm", and any notes from the norm check.

## Tips

- Every part is closed and watertight: the head and thread are one body, with no hidden faces inside. That suits 3D printing, exporting and Booleans.
- Markings stay plain polygons when **Subdivision** is on, so the lettering stays crisp.
- The polygons are tagged by part (**Head**, **Thread**, **End**, **Marking**, **Nut**, **Washer**), so you can select or assign materials to one part.
- Lettering knows 0 to 9, A to Z, dash, dot, slash and space. Other characters are left out, with a note.
- Thread pitches and the thread profile follow the norms. Head sizes, length ranges and wrench sizes are guide values.
- Scripts add it with `meshop.create type:qk.screws`.

## Related

- [Mesh Stack selections](../panels/mesh-stack-selections.md)
- [Cylinder](cylinder.md), [Text](text.md)
