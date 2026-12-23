<!-- Operandi User Guide: Simulation rules. Provisional names: PHYS-Q30. -->
<!-- requires-feature: physics -->
# Simulation rules

A **rule** changes particles, the points of a Material Body or the points of a cloth while the simulation runs. Once a frame, on every particle or point where its condition holds, it sets one value. With rules and [values](particles.md#values), one setup can wake grains where a glowing tip passes, push hot particles up, count how long something has burned, or take particles out when they fall too far.

Rules belong to a Dynamics Solver. Select the solver; its **Rules** section lists them. Click **Add Rule** to add one.

| Row | What it does |
|---|---|
| **Rule 1**, **Rule 2**… | Turns the rule on or off. The ✕ deletes it. |
| **Target** | The Particles item, the sand, snow, soil or slurry Material Body, or the cloth it changes. |
| **When** | The condition. Empty means everywhere. |
| **Set** | The value it sets: a name such as `sleep`, `stick`, `remove`, a cloth's `inflate`, `stiffness`, `pin`, `goal`, or one of your own, or `vx`, `vy`, `vz` for the speed along an axis. |
| **To** | The new value. |

Type in **When** or **To** and press Enter. Rules run in their order, so a later rule sees what an earlier one set. A rule the solver can't run (no target, a name `near()` can't find) is listed on the solver's tab and left out.

## Writing conditions and values

**When** and **To** are small formulas worked out for every particle or point:

- `@name` reads one of its values: `@heat`, `@sleep`, `@stick`. A value it doesn't have yet is 0 (`stiffness` is 1). `@torn` is 1 on a cloth point whose cloth has torn there.
- `@hit` is 1 while the particle or point touches a body at the end of the frame, else 0. `@hitX`, `@hitY`, `@hitZ` are where on the body it touches, `@hitNX`, `@hitNY`, `@hitNZ` the way out of the body there, and `@hitSpeed` how fast it moves against the body. Only a target whose rules read one of them gets them. A touch that starts and ends between two frames is missed.
- `@x`, `@y`, `@z` are where it is, `@vx`, `@vy`, `@vz` how fast it moves along each axis, `@speed` how fast it moves, `@age` how many seconds a particle has lived, `@id` its number.
- `frame`, `time` (seconds), `dt` (seconds per frame) and `pi`.
- `near(Ember)` is the distance to the item named Ember, which may be animated. Put names with spaces in quotes: `near("Big Ember")`.
- `posx(Ember)`, `posy(Ember)`, `posz(Ember)` are where that item is, for a target such as a cloth's `pinX` (see [Cloth](cloth.md#values-the-cloth-reads)).
- `rand()` is a random number from 0 to 1, different for each particle and each frame, the same every time you simulate.
- `around(@burn, 0.05)` is the largest `burn` among the other particles or points of the same target within 0.05 m (0 when there are none). This is how something spreads from neighbour to neighbour: fire along a cloth, a glow through a heap of grains. The distance is a plain number.
- `+ - * / % ^`, brackets, and `abs`, `min`, `max`, `clamp(x, low, high)`, `sqrt`, `sin`, `cos`, `floor`, `smoothstep(low, high, x)`, `if(condition, then, otherwise)`.
- Comparisons `<`, `<=`, `>`, `>=`, `==`, `!=` give 1 or 0; join them with `&&` (and), `||` (or), `!` (not).

## Examples

- Sleeping grains fall where a glowing tip passes: give the emitter `sleep` 1, then **When** `near(Tip) < 0.02`, **Set** `sleep`, **To** `0`.
- Hot particles rise: **When** `@heat > 0.5`, **Set** `vy`, **To** `2`.
- A burn timer: **Set** `burnt`, **To** `@burnt + dt`. Then a second rule takes the particles out after two seconds: **When** `@burnt > 2`, **Set** `remove`, **To** `1`.
- Count how often grains land: **When** `@hit > 0 && @was == 0`, **Set** `landings`, **To** `@landings + 1`, followed by **Set** `was`, **To** `@hit`.
- Some particles stick, at random: **When** `rand() < 0.3 && @age < dt`, **Set** `stick`, **To** `1`.
- Fire spreads along a cloth: **Set** `burn`, **To** `max(@burn, around(@burn, 0.05))`, after a first rule that lights one point. [Cloth](cloth.md#values-and-burning) shows a whole burning flag.

Particles a rule changes are simulated on the processor, not the graphics card. Liquids and rigid bodies don't take rules yet. On a cloth, `@age` is 0 and `@id` is the point's number in the mesh.

## Scripts

`operandi.physics.rule.add target:<item> when:"@y > 1" set:heat to:1` adds a rule, `operandi.physics.rule.set index:1 attr:to value:"@heat + dt"` changes one part (`enable`, `target`, `when`, `set` or `to`), and `operandi.physics.rule.remove index:1` deletes it. `operandi.physics.query` lists every solver's rules under `rules`.

## Related

- [Particles](particles.md)
- [Sand, snow, soil and liquids](sand-snow-liquids.md)
- [Rigid-body physics](rigid-body-physics.md)
