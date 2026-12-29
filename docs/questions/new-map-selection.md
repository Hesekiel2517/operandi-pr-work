# New vertex maps and the selection

Rules NMS-01..16. What isn't measured:

- **NMS-Q1 (answered 2026-12-29, NMS-15, NMS-16).** Colour and absolute
  morph maps follow the selection like weight maps.
- **NMS-Q2 (open).** Do selected points that are hidden or locked get the
  value? Until it's measured they do (`new_map_points.rs`).
- **NMS-Q5 (open).** In Materials mode, and the other tag modes, does a
  new map start on the selected regions? Until it's measured every point
  gets the value, as before.
- **NMS-Q6 (open).** NMS-11 was checked in Polygons mode. In Items mode,
  are points of hidden or locked polygons left out too? Until it's measured
  every point gets the value there (NMS-06), as before.
- **NMS-Q7 (open).** A point used by a hidden and a locked polygon and by
  no free one: it gets no value, since NMS-11 asks for a free polygon.
