# Element Move: options from the 26 Dec 2026 spec (EMV-30..62)

- **EMV-Q06 (open).** Symmetry with a selection (EMV-40): a selected point's
  counterpart moves too, selected or not, so the mesh stays symmetric.
- **EMV-Q07 (open).** Several active meshes: each mesh keeps to its own
  selection, and one with nothing selected moves freely, as before.
- **EMV-Q08 (open).** Use Connectivity, Rigid Connections and Edge Loops with
  a selection: the usual points, cut down to the selected ones.
- **EMV-Q09 (open).** The handle's axes under another Action Axis or a tilted
  work plane: ours run along the world axes, as Position X, Y and Z do.
- **EMV-Q10 (open).** The small rings (EMV-34, two-axis moves by their look):
  ours are Move's plane circles.
- **EMV-Q11 (open).** Does a drag of the handle go on counting in Position?
  Ours does; only a new grab starts at 0 (EMV-33).
- **EMV-Q12 (open).** Range or Connected Elements changed while an element is
  held: ours is for the next grab, and the held one keeps its weights.
- **EMV-Q13 (open).** A third falloff: each mixes with the result before it, as
  added falloffs do elsewhere. Symmetry: a far-side point is weighed at its
  mirror position.
- **EMV-Q14 (open).** A falloff edited while an element is held: ours is for the
  next grab.
