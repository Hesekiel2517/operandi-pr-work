# Radial Align: the first click, the center and the handles

Measured 2026-12-28 in Circle mode (RAC-01 to RAC-18): the first click or drag
puts the center on the average of the selection's border points, and a second
click changes nothing. Moving the center moves the lead patch's circle (RAC-07,
RAC-15, RAC-17).

- **RAC-Q01 (open).** Filled blocks of points (3 x 3 and up, two full rows) in
  Vertex mode: no rule was found. Our own choice: the center handle stands on
  the first run of points Operandi makes of them, whose circle it is
  (`deform_finish.rs` `lead_run`, 2026-12-28).
- **RAC-Q02 (open).** Which one leads with several edge loops or groups of
  points. Operandi uses the first run, as before. Polygons follow RAC-14.
- **RAC-Q03 (open).** RAC-06 measured a sideways drag in empty space, which
  changes only Radius. Up and down still turns Start Angle (PF-04).
- **RAC-Q04 (not built yet).** RAC-16: with several patches a new Radius
  changes every circle by the same amount. Operandi gives them all the same
  Radius, as before.
- **RAC-Q05 (open).** What the center does in Arc and N-Sided. It moves only the
  handles there, as before.
- **RAC-Q06 (open).** Dragging the gizmo's small arrows, typing Center in the
  panel, and dragging the center handle with two patches weren't measured by
  hand. All three set the Center value, which does move the circle (RAC-17), so
  Operandi shows it at once.
- **RAC-Q07 (open).** A patch with a hole has two borders. The center moves only
  the one the handles stand on.
