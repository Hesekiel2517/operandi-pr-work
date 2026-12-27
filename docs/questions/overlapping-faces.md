# Overlapping faces in one plane: which one renders

Operandi's own rule, not a measured one (`operandi-cycles/src/overlaps.rs`,
2026-12-27): of two faces that face the same way the later one shows (item
order, then polygon order; a light over everything), as the 3D view draws
them. Of two that face opposite ways, each shows on its own side.

- **OVF-Q01 (open).** Which of the two does the reference's renderer show, in
  one mesh and between two items?
- **OVF-Q02 (open).** Is the overlap lit exactly like the faces around it?
