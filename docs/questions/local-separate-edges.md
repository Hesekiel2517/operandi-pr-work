# Local Action Center: several separate edges

The rules are LCE-01 to LCE-33 (#2178; `transforms/action_center.rs`
`lone_edge_axes`, 2026-12-26).

**Deliberate differences** (our own rules):

- **LCE-30 (Jason, 2026-12-26: "Yes, all edges the same").** Y runs along every
  lone edge, so one Scale Y stretches each along itself. In the reference,
  edges at right angles share one set of axes.
- **LCE-32.** Rotate follows from that: the first piece turns about the world's
  axes and every other edge gets the same turn in its own axes.
- **LCE-33.** Among several pieces, an edge's Z points to its positive side
  (largest part positive), as a polygon piece's does. In the reference Z keeps
  facing outward, so Move Z pushes opposite-facing edges apart; here they all
  go the same way. An edge selected alone keeps its measured frame.

Open:

- **LCE-Q01 (open).** Round a cylinder the positive side changes over at two
  places, so two neighbouring edges there move and turn against each other.
  Polygon pieces have the same.
- **LCE-Q02 (open).** An edge on no polygon, or between polygons whose normals
  cancel, isn't measured among several pieces. Operandi runs Y along it and
  takes Z from the item's Y (its Z for a steep edge). Alone it keeps AC-73.
- **LCE-Q03 (open).** A lone edge selected together with joined edges isn't
  measured. When the lone edge is the first piece, the joined ones keep their
  own frame and turn about the world's axes. When a straight row is the first,
  every lone edge and joined piece turns about the world's axes, and the row
  in its own AC-73 frame.
- **LCE-Q04 (open).** The handle sits on the piece picked last (AC-75, Jason,
  2026-11-21); LCE-03 measured it on the first piece in the mesh.
