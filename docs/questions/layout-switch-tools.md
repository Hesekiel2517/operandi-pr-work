# Switching layouts with a tool on

- **LSW-Q1 (open).** Pen after a layout that changes the selection mode
  (LSW-22): the reference keeps Pen on, and the next click starts a new
  polygon. Ours finishes the polygon and drops Pen, because our Pen only
  works in Polygon mode. Does the reference's Pen draw in Items mode when
  started there, or only when it was already on?
- **LSW-Q2 (open).** Tools a kit brings that listen to the view themselves:
  what happens to one on a switch? Ours refuses the switch ("Drop the tool
  before switching layouts"), since the tool is tied to the view it started
  in.
- **LSW-Q3 (open).** Only Pen and a transform tool were measured (LSW-20,
  LSW-21). Ours keeps every built-in tool on the same way, with the dragged
  amount. Is there one the reference drops or finishes instead?
