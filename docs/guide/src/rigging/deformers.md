<!-- help-ids: item.addDeformer, weightMap.addDeformer, deform.lattice.create, Lattice, deform.wrap.create, Wrap, deform.spline.create, Spline, deform.bezier.create, Bezier, deform.crvConst.create, Curve Constraint ; template: panel ; since: 0.1.0 -->
# Deformers

A **deformer** bends, twists or moves a mesh without changing its own points, so
you can key it, change it later or take it off again. The **Deformers** tab puts
one on with a click. It is in the **Setup** set at the top of the toolbox.

## Add a deformer

1. Select the mesh. With several meshes selected, they all get the deformer and
   move together.
2. To limit it to a part, select a weight map in the
   [Vertex Maps](../panels/vertex-maps.md) list. Selected polygons don't limit it.
3. Click a button.

Most deformers come with an **effector**: a locator that does the bending. It is
selected right away, so you can move, turn or scale it with the usual tools. At
first the mesh looks the same, because the effector hasn't moved yet.

| Button | What it does |
|---|---|
| **Bind…** | Binds the mesh to a skeleton (needs **Setup**) |
| **Transform** | Moves, turns and scales the mesh with the effector |
| **Rotation** | Turns the mesh with the effector |
| **Spline…** | Bends the mesh along a row of nodes you can drag |
| **Bezier…** | The same, with nodes that have tangent handles |
| **Bend** | Bends the mesh |
| **Twist** | Twists the mesh around the effector |
| **Magnet** | Pulls the points near the effector along with it |
| **Curve Constraint…** | Pulls the mesh toward a curve |
| **Lattice…** | Puts a cage of control points around the mesh |
| **Wrap…** | Bends the mesh with a simpler mesh around it |
| **Morph** | Blends in the morph map picked in the Vertex Maps list |
| **MDD File…** | Plays a point cache file on the mesh |

Each click is one undo step. The new deformer goes on top of the mesh's Mesh
Stack, after the ones it already has. Its settings are in
[Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md).

## The Spline window

**Spline…** lays a row of **nodes** along the mesh, with a smooth curve through
them. Drag a node and the mesh bends with the curve.

| Name | What it does | Default |
|---|---|---|
| **Use Selected Mesh** | Puts a node on each point of the selected mesh's own curve instead; the other rows are then not used | off |
| **Number** | How many nodes, 2 to 100 | 3 |
| **Axis** | The direction the row runs in | the mesh's longest side |
| **Length** | From the first node to the last | the mesh's length that way |

The row is made around the middle of the scene. The nodes are ordinary locators:
select one, then move it.

- Each part of the mesh follows the nearest place on the curve. Parts past the ends
  go straight on, so they move too.
- If the curve doesn't lie right, turn on **Setup** and move the nodes there. That
  moves the row without bending the mesh. Turn **Setup** off again to bend.
- To add a node, duplicate one: the copy comes right after it in the row. To take
  one away, delete it.
- The curve shows while the mesh or a node is selected. The dimmer line is the curve
  from Setup.

The step's properties have more:

| Name | What it does | Default |
|---|---|---|
| **Elastic** | At 100% the mesh stretches along with the curve, at 0% it keeps its length | 100% |
| **Slide** | Moves the mesh along the curve | 0 m |
| **Use Twist** | Turning a node about the **Curve Axis** twists the mesh there | off |
| **Use Scale** | Scaling a node makes the mesh thicker or thinner there | off |
| **Align To Spline** | Off: **Use Twist** turns about the Curve Axis itself, not about the bent curve | on |
| **Curve Axis** | Which axis of the nodes runs along the curve | the window's **Axis** |

To follow a curve you drew in another mesh, add the **Spline Deformer** step in the
Mesh Ops list instead.

## The Bezier window

**Bezier…** has the same rows as **Spline…** and bends the mesh the same way, but you
shape the curve with **tangents**: select a node with no tool on and drag one of its
two square handles.

- The two handles stay in line. Turn on **Break** in the node's user channels to set
  each side by itself.
- Turning or scaling a node doesn't change its tangents.

## The Curve Constraint window

**Curve Constraint…** pulls the mesh toward a curve. Pick the mesh that holds the
curve in **Curve** and click **OK**. Move or edit that curve later and the mesh
follows.

| In the step's properties | What it does | Default |
|---|---|---|
| **Curve Item** | The mesh that holds the curve; (none) uses the mesh's own | what you picked |
| **Curve Index** | Which of its curves, counting from 0 | 0 |
| **Use All Curves** | Every curve, one after the other | off |
| **Threshold** | Points farther away than this don't move; 0 pulls every point | 1 m |
| **Falloff Threshold** | The pull fades out toward the Threshold. Off: every point inside it goes right onto the curve | on |
| **Invert** | Pushes away from the curve instead | off |
| **Strength** | How much of the pull | 100% |

## The Lattice window

**Lattice…** asks a few things first. Nothing is made until you click **OK**.

| Name | What it does | Default |
|---|---|---|
| **Division X**, **Y**, **Z** | How many parts the cage has along each side | 2, 4, 2 |
| **Auto Fitting** | The cage starts as exactly the mesh's box. Off: a 1 m box at the mesh's origin | on |
| **Parent to** | The item the cage goes under, so it moves along with it | the mesh |

The control points are locators under the cage. Select one or more and move them
to shape the mesh.

## The Wrap window

**Wrap…** lets a simple mesh, the **cage**, bend a detailed one inside it.

1. Make a closed mesh around the detailed one, for example a cube or a rough copy.
2. Select the detailed mesh and click **Wrap…**.
3. Pick the cage in **Cage Mesh** and click **OK**. Nothing is made until then.
4. Move, turn or scale the cage's **points**. The mesh inside follows.

- Moving the cage as an item does nothing. Only its points count.
- Both meshes are lined up by their own coordinates, so keep their origins in the
  same place.
- Points outside the cage stay where they are.
- The cage must be closed, with all its polygons facing the same way. If it isn't,
  the step says so and the mesh stays as it is.
- After adding or removing points on the cage, click **Rebind** in the step's
  properties.

If you want the mesh to follow the cage as an item too, use the
[Cage Deformer](cage-deformer.md).

## Related

- [Skin influences](skin-influences.md)
- [Cage Deformer](cage-deformer.md)
