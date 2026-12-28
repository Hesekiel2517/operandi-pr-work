<!-- help-ids: strand.grow, Grow Strands ; template: tool ; since: 0.1.2 -->
# Grow Strands

Grow Strands is a Mesh Stack operation that grows strands out of a surface: hair on a head, fur on an animal, grass on the ground, wires out of a panel. Each strand is a polyline, so a [cloth](../animation/cloth.md) with **Strands** on can simulate it as hair.

## How to use

1. Select the mesh to grow from and choose Add Operator > Curves > **Grow Strands** in the Mesh Stack.
2. Set **Strands**, **Length** and **Segments**. To grow from only part of the mesh, pick its polygons with the operation's **Selection**.
3. To simulate the strands, turn **Keep Surface** off (so only the strands are left), freeze the stack, make the mesh a cloth and turn **Strands** on. Attach the roots to the head's rigid body (the **Strand Roots** weight map holds them), or turn **Pin Roots** on so they ride on the item. On a head that bends or changes shape (skinned, morphed or with its own Mesh Stack), turn **Pin Roots** on and set the cloth's **Ride On** to the head.
4. For thick hair or fur, set **Guide Every** (for example 10) so only every tenth strand is simulated and the rest follow.

The same **Seed** always grows the same strands.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Strands** | How many strands grow, spread over the surface by area. | 200 |
| **Length** | How long each strand is. | 100 mm |
| **Length Random** | Up to this share shorter, at random. | 20% |
| **Segments** | Segments per strand. More bend more smoothly and cost more to simulate. | 12 |
| **Lean** | How far each strand turns from the surface's normal towards −Y by its tip. | 0% |
| **Curl Radius** | Strands wind round their line by this radius. 0 is straight. | 0 mm |
| **Curl Turns** | How many times a strand winds round over its length. | 3 |
| **Density Map** | The name of a weight map on the surface. More strands grow where it is higher and none where it is 0. Empty grows them evenly. | (empty) |
| **Guide Every** | Every this-many-th strand is a guide (in the **Strand Guides** map): a cloth simulates only the guides and the strands between follow them. 0 simulates every strand. | 0 |
| **Clumps** | How many clump centres there are when there are no guides. With guides, the guides are the centres. | 0 |
| **Clump** | How far strands gather towards their nearest clump centre's shape at their tips. Less at the roots. | 0% |
| **Frizz** | Each point is moved at random by up to this much, more towards the tip. The roots stay put. | 0 mm |
| **Seed** | Another seed gives other roots and lengths. | 1 |
| **Keep Surface** | Keeps the polygons the strands grow from. | On |
| **Pin Roots** | Weights each root and the point after it in the **Pin** map, so a cloth's roots ride on the item and keep their direction. | Off |

## Weight maps

- **Strand Roots**: 1 on the first point of every strand. Attach these points to a body.
- **Strand Along**: 0 at each root to 1 at its tip.
- **Strand Guides**: 1 on the root of every guide strand (only with **Guide Every** above 0). A cloth with **Strands** on simulates these strands; every other strand follows the three guides nearest its root.

## Related

- [Cloth](../animation/cloth.md): Strands, for simulating hair.
