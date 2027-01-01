<!-- help-ids: view.topologyMode, Constrain to Background, Merge Instance ; template: concept ; since: 0.1.0 -->
# Topology Mode, Constrain to Background and Merge Instance

## Topology Mode

**Topology Mode** draws the active meshes over the background meshes,
see-through, in the active 3D view, so the new mesh you are building stays
visible on top of the model under it. Click it again to turn it off.

## Constrain to Background

**Constrain to Background** makes points you add or move stick to the
surface of the background meshes. The Topology tab's tool buttons turn it
on for you; this button turns it on or off for every tool.

**Geometry Constraint** decides where a moved point lands:

- **Screen Axis**: on the surface you see behind the point. In a perspective
  view this can shift points sideways as well as up or down.
- **Vector**: where the point's own move first meets the surface. Until the
  move reaches the surface, the point moves freely. Pick this to push points
  straight down onto a model.
- **Point**: on the closest place of the surface.

**Offset** then lifts each point off the front of the surface, square to the
triangle it landed on. On a curved surface that makes an even grid slightly
uneven; set Offset to 0 to keep it even. A point that meets nothing stays
where the tool put it.

## Merge Instance

With a mirrored instance in use (from **Instance Mirror**), **Merge
Instance** bakes the selected mesh's one instance back into it, placed where
the instance is, and removes the instance item. Use it to make a symmetric
mesh whole again when you've finished one half.

## Related

- [Topology tab](index.md)
- [Mirror](../duplicate/mirror.md)
