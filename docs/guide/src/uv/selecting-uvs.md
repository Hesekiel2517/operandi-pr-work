<!-- help-ids: ; template: concept ; since: 0.1.2 -->
# Selecting UVs

In the UV view you select UVs with the same clicks as in a 3D view, in
Vertices, Edges or Polygons mode.

## Points along a UV seam

A point on a UV seam shows up as more than one dot in the UV view, one on
each side of the seam. Clicking a dot in the UV view selects **that dot
only**. The point counts as selected in the 3D views too, but a UV tool
(Move, Rotate, Scale ...) moves just the dots you picked, and the tool's
handle sits at them.

- **Shift**-click another dot of the same point to add it.
- **Ctrl**-click (**Cmd**-click on a Mac) a dot to drop it.
- Paint and lasso selection in the UV view work the same way, dot by dot.
- Selecting a point in a **3D view** selects all of its dots.
- Dots that sit exactly on top of each other are picked together, since
  you can't tell them apart.

A selection command that doesn't work dot by dot (Select All, Grow,
switching mode ...) selects the points whole again. Dot picks are not
saved with the scene: a reopened scene has those points selected whole.

## Related

- [Fit UVs](fit-uvs.md)
- [Flip U and Flip V](flip-uvs.md)
