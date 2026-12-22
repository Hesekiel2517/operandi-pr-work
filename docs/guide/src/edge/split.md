<!-- help-ids: Edge Split, edge.split, Split Normals, edge.splitNormals, Vertex Normal Tools... ; template: tool ; since: 0.1.0 -->
# Split, Split Normals and Vertex Normal Tools

Commands that separate the mesh, or its shading, along edges.

## The commands

| Button | What it does |
|---|---|
| **Split...** | Cuts the mesh apart along the selected edges, so each side gets its own points. |
| **Split Normals** | Makes the selected edges shade sharp without cutting the mesh. |
| **Vertex Normal Tools** | Opens the Vertex Normal Tools palette: hard edges and the vertex normal map. |

## Gap and Cap Sections

Split has two settings:

| Setting | What it does |
|---|---|
| **Cap Sections** | Closes each side of the cut with a polygon. Works when the selected edges make a closed loop; other cuts stay open. |
| **Gap** | Opens the cut by this distance. Each side moves back by half of it. |

**Split...** opens a dialog with both. Choose **OK** to cut, or **Cancel** to
leave the mesh as it was. The dialog remembers your last values.

You can also set them in two other places:

- In the [Mesh Stack](../panels/mesh-stack-tool-steps.md), add an **Edge Split** step and
  set them in its properties. You can change them at any time.
- As a typed command, for example `edge.split caps:true gap:10mm`.

Points move along the edges beside the cut, so on slanted edges, and on the
outside of a corner, the opening isn't the same width everywhere. A point
stops when it reaches the end of the edge it moves along.

After Split nothing stays selected.

## Related

- [Edge tab](index.md)
- [Selection: loops and rings](../selection/loops.md)
