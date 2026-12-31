<!-- help-ids: item.addDeformer, weightMap.addDeformer, deform.lattice.create, Lattice ; template: panel ; since: 0.1.0 -->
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
| **Bend** | Bends the mesh |
| **Twist** | Twists the mesh around the effector |
| **Magnet** | Pulls the points near the effector along with it |
| **Lattice…** | Puts a cage of control points around the mesh |
| **Morph** | Blends in the morph map picked in the Vertex Maps list |
| **MDD File…** | Plays a point cache file on the mesh |

Each click is one undo step. The new deformer goes on top of the mesh's Mesh
Stack, after the ones it already has. Its settings are in
[Mesh Stack tool steps](../panels/mesh-stack-tool-steps.md).

## The Lattice window

**Lattice…** asks a few things first. Nothing is made until you click **OK**.

| Name | What it does | Default |
|---|---|---|
| **Division X**, **Y**, **Z** | How many parts the cage has along each side | 2, 4, 2 |
| **Auto Fitting** | The cage starts as exactly the mesh's box. Off: a 1 m box at the mesh's origin | on |
| **Parent to** | The item the cage goes under, so it moves along with it | the mesh |

The control points are locators under the cage. Select one or more and move them
to shape the mesh.

## Related

- [Skin influences](skin-influences.md)
- [Cage Deformer](cage-deformer.md)
