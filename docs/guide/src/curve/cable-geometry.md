<!-- help-ids: cable.geometry, Cable Geometry ; template: tool ; since: 0.1.2 -->
# Cable Geometry

Cable Geometry is a Mesh Stack operation that turns the curves and lines of a mesh into real cable meshes: round or flat cables with bevelled ends, sheaths with wires fanning out of them, bundles held by cable ties, and stripped ends with bare or stranded copper.

## How to use

1. Draw one or more curves in a mesh item of their own. Cables have real-world size: the default **Radius** is 3 mm.
2. Select the mesh and choose Add Operator > Curves > **Cable Geometry** in the Mesh Stack.
3. Change **Radius**, **Sides** and **Profile** in the Properties panel. The cables update as you edit the curves.

The drawn curves are replaced by the cables. Turn on **Keep Curves** to keep them.

## A sheath with wires

1. Draw the sheath as one curve.
2. Draw each wire as its own curve, starting exactly at an end point of the sheath (snap onto that point).
3. Set **Wire Radius** to the wires' radius, or give the wires a smaller radius with the `cable_radius` weight map.

The sheath gets a hollow mouth at that end, and every wire starts hidden inside it on its own slot, leaves the mouth parallel to the sheath and bends onto its curve over **Fan Length**. **Slot Order** sets the order of the wires round the mouth, for example `3,1,2@40` (path numbers, then a start angle in degrees; several mouths are separated by `;`). **Assign Slots** in the operation's **Slots** section (or `cable.assignSlots`) writes the order that sorts the wires round each mouth by the direction they leave in, so none cross; the operation's note shows that order until it is applied. It is taken at the current frame and isn't updated by itself, so the cable doesn't jump over time.

## A bundle with cable ties

1. Draw the bundle's path as one curve (the guide).
2. Set **Bundle Count** to the number of cables in the bundle. The guide becomes that many cables, packed side by side and turned along the path by **Bundle Twist**.
3. To let single cables leave the bundle, draw each of them as its own curve starting exactly at an end point of the guide (snap onto that point, or stay within **Lead Snap**). With **Connect Leads** on, every such curve takes a cable of the bundle and runs on as one tube; it fans out over **Fan Length**.

Cable ties sit every **Tie Spacing** along the bundle, slid by **Tie Offset**. The built-in tie is a flat zip tie at real size: its strap wraps tightly round the cables, goes through the head and ends **Tie Tail** above it. With **Tie Auto Length** on, a strap too short for a thick bundle grows tooth by tooth. **Tie Bulge** pinches the cables together at each tie.

To use your own tie instead, model it in the same mesh round the origin with the cable running along +Z, and give its polygons the part `qk_tie` (Polygon > Set Part). Set **Tie Fits Diameter** to the bundle diameter you modelled it for; every copy is scaled to its bundle. The model itself is left out of the result.

Profiles apply to single cables only: a bundle stays round.

## Radius per point

A weight map named `cable_radius` on the curve points sets the radius per point. With **Radius Map Units** at **Millimetres**, a value of 150% means 1.5 mm; with **Factor** it multiplies **Radius**. Leave **Radius Map** empty to use `cable_sim_radius` when it is there and `cable_radius` otherwise, or type `(none)` to use **Radius** alone.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Radius Map** | The weight map with the radius per point. Empty: automatic. | empty |
| **Radius Map Units** | How the map's values are read: millimetres, or a factor of **Radius**. | Millimetres |
| **Radius Scale** | Multiplies every radius. | 100% |
| **Radius** | The cable radius where no map value applies. | 3 mm |
| **Wire Radius** | Curves that branch off another curve get this radius, so they become wires of a sheath. 0 is off. | 0 mm |
| **Profile** | The cross-section of single cables: **Round**, **Flat Oval**, **Rectangle**, **Twin**, **Ribbon** or **Custom**. Sheaths and wires stay round. | Round |
| **Profile Points** | Points round a profiled cable. | 32 |
| **Profile Aspect** | Width over height of **Flat Oval** and **Rectangle**. **Radius** is half the height. | 3 |
| **Profile Corner** | Corner rounding of **Rectangle**, as a share of the height. | 30% |
| **Profile Conductors** | How many conductors a **Ribbon** (and a flat cable's stripped end) has. | 3 |
| **Profile Rotation** | Turns the profile round the cable. | 0° |
| **Keep Curves** | Keeps the drawn curves next to the cables. | Off |
| **Subdivide (0 = Auto)** | Extra rings between the curve points. Auto keeps drawn curves under about 12° per ring; lines stay at 1. | 0 |
| **Curve Segments** | Pieces per curve point when a drawn curve is cut into rings. | 8 |
| **Sides** | Sides of a sheath or single cable. | 12 |
| **Wire Sides** | Sides of a wire. | 8 |
| **Sheath Wall** | Wall thickness at a sheath's mouth, as a share of its radius. | 20% |
| **Insert Depth** | How deep the wires start inside the sheath, in sheath radii. | 3 |
| **Fan Length** | How far the wires take to bend from their slot onto their curve, in sheath radii. | 4 |
| **Open Ends** | Every free sheath end becomes an open mouth. | Off |
| **Strip Ends** | Which ends lose their insulation: **None**, **Free Ends**, **Start**, **End** or **Both**. Only free ends are stripped, never one inside a sheath. | Free Ends |
| **Strip Length** | How much insulation is cut off. | 8 mm |
| **Conductor Ratio** | Conductor radius over cable radius. | 55% |
| **Strand Detail** | **Coarse**: one bare conductor. **Tubes**: every strand as its own tube. **Polylines** is built as **Tubes** for now. | Coarse |
| **Strand Count** | 7, 19 or 37 strands (other numbers snap to the nearest). | 19 |
| **Strand Lay** | Lay length of the strands, in conductor diameters. | 12 |
| **Strand Rings** | Rings along a bare conductor or strand. | 8 |
| **Strand Jitter** | How irregular the strands are. | 15% |
| **Strand Splay** | How far the strands spread at the tip. | 20% |
| **Seed** | Another seed gives other random strands. | 1 |
| **Slot Order** | The order of the wires round a mouth (see above). | empty |
| **Cable Materials** | Names for the cables of a bundle, separated by commas, used in turn. Empty: `<guide material> Cable 1`, `Cable 2` and so on. | empty |
| **Conductor Material** | The material of bare conductors and strands. Empty: `Copper`. | empty |
| **Output** | **Faces**, **Subdivision** or **Catmull-Clark** polygons. Under subdivision the rings are placed so the smooth surface keeps the radius. | Faces |
| **Edge Width** | The bevel at cable ends and mouths, as a share of the radius. | 6% |
| **Up Vector X**, **Y**, **Z** | Which way the first ring's seam faces. | 0, 1, 0 |
| **Twist (°/m)** | Turns the rings along the cable. | 0 |
| **Use Sim Frames** | Lines that carry a `cable_normal` colour map take their ring frame from it instead of from **Up Vector**. | On |
| **Bundle Count** | Cables per guide curve. 0 builds single cables and sheaths. | 0 |
| **Bundle Twist (°/m)** | Turns the bundle's cables round each other along the path. | 0 |
| **Connect Leads** | Curves starting at a guide's end take a cable of the bundle (see above). | On |
| **Lead Snap** | How close a curve's end must be to a guide's end to count as connected. | 5 mm |
| **Ties** | Stamps cable ties onto bundles. | On |
| **Tie Spacing** | Distance between ties. 0 is no ties. | 50 mm |
| **Tie Offset** | Slides the row of ties along the bundle. | 0 mm |
| **Tie Rotation** | Turns every tie round the bundle. | 0° |
| **Tie Jitter** | Turns each tie by a random amount, as a share of a full turn (from **Seed**). | 0% |
| **Tie Scale** | Size of the ties. | 100% |
| **Tie Fits Diameter** | The bundle diameter your own tie was modelled for. 0: its smaller X/Y extent. | 0 mm |
| **Tie Bulge** | How tightly each tie pinches the cables together. | 0% |
| **Tie Tail** | How much strap the built-in tie leaves above its head. | 20 mm |
| **Tie Auto Length** | A strap too short for the bundle grows until it closes. | On |
| **Tie Material** | The ties' material. Empty: `ZipTie` for the built-in tie, your tie's own material otherwise. | empty |

## Materials

Every cable keeps its curve's material and part. A wire with the same material as its sheath gets its own name, `<sheath material> Core 1`, `Core 2` and so on, so you can colour each wire in the Shader Tree. A bundle's cable takes the material of the curve connected to it when that differs from the guide's, otherwise a name from **Cable Materials**. Bare conductors and strands get **Conductor Material**, ties **Tie Material**. Ties stay plain polygons when **Output** is a subdivision surface.

## Custom profiles

1. Draw the cross-section as one polygon in the XY plane, round the origin, in the same mesh. Its height is the cable's diameter.
2. Give it the part `qk_profile` (Polygon > Set Part).
3. Set **Profile** to **Custom**.

The profile polygon is left out of the result.

## Tips

- The point count of the cables depends only on the curves' point counts and the properties, never on their shape. Animated curves keep a stable mesh, so motion blur and caches work. A bundle's ties count by its length, so a bundle keeps its ties as long as its curve keeps its length.
- A note under the operation says when a bend is too tight for the radius (raise **Subdivide**) or when the wires don't fit into the sheath.

## Related

- [Curve tab](index.md)
- [Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md)
