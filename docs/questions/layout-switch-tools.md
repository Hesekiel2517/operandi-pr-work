# Switching layouts with a tool on

Only a transform tool and Pen were measured (LSW-20 to LSW-22).

- **LSW-Q1 (open).** Known difference. After a layout that changes the
  selection mode, the reference keeps Pen on and the next click starts a new
  polygon (LSW-22). Ours finishes the polygon but drops Pen, because our Pen
  only works in Polygon mode. Does the reference's Pen draw in Items mode
  when started there, or only when it was already on?
- **LSW-Q2 (open).** Tools a kit brings that listen to the view themselves:
  what happens to one on a switch? Ours refuses the switch ("Drop the tool
  before switching layouts").
- **LSW-Q3 (open).** Every other built-in tool: does it stay on, get finished
  or get dropped? Ours refuses the switch, as it did before.
