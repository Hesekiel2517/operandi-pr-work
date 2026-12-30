# Switching layouts with a tool on

Measured: transform tools, Pen, Cube, Bevel, Edge Bevel and Loop Slice
(LSW-20 to LSW-27).

- **LSW-Q1 (open).** Known difference, with or without a layout switch.
  Choosing Items keeps the result but drops the tool; the reference keeps the
  tool on, and with Cube or Pen the next drag or click starts a new shape
  (LSW-22, LSW-26). Our Pen only works in Polygon mode. Which tools can be
  started in Items mode? (LSW-28 and LSW-29 are still being measured.)
- **LSW-Q2 (open).** Tools a kit brings that listen to the view themselves:
  what happens to one on a switch? Ours refuses the switch ("Drop the tool
  before switching layouts").
- **LSW-Q3 (open).** The other built-in tools: do they stay on, get finished
  or get dropped? Ours behave as before; most refuse the switch.
