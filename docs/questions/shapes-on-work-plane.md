# Making things on a fixed work plane

- **WPT-Q01 (open).** Where does a click land for Curve, B-spline, Pen,
  Bezier and Sketch on a tilted plane, and which axes do Bezier's and
  Sketch's typed points use? Typed Curve, B-spline and Pen points are
  measured (WPT-17: the plane's axes, from its centre), but building only
  half would make typing and clicking disagree. Until it's measured these
  tools keep using the nearest major plane through the centre (2026-12-25).
- **WPT-Q02 (open).** Does symmetry mirror a shape DRAWN on a fixed plane
  across the plane's X, as it does a typed one (WPT-19)? Until it's checked
  by hand, symmetry mirrors new shapes across the world's axis as before
  (2026-12-25).
- **WPT-Q03 (measured, not built).** The one-shot New Vertex command counts
  in the item's own coordinates (WPT-17a). Operandi reads them as world
  coordinates (2026-12-25). The work plane plays no part in either.
