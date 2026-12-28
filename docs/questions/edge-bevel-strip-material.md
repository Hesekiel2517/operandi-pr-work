# Which side Edge Bevel and Edge Chamfer take their material from (#2750)

- **EBC-Q-MAT1 (open) The side a strip copies.** The new polygons copy one
  neighbour's material, part, polygon sets and smoothing. Which one the
  reference takes isn't known to us. Built: a run of edges copies one side all
  along, the one with more polygons beside the run (a cylinder's wall, not its
  cap). With as many on both sides: the side most of its edges took before,
  the polygon left of the edge from its lower point number to its higher one.
- **EBC-Q-MAT2 (open) Single edges and corners.** Unchanged: a single edge,
  and edges that meet three or more at a point, each take the polygon on the
  left as above, and the polygons that close a corner copy the first one there.
