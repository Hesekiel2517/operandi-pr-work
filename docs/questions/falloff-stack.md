# Falloffs: two at once, and with a tool open

- **FO-Q15 (answered 2026-12-29, TWF-01..03).** Both falloffs show their
  handles and all of them work at once. Where they overlap the tool's handle
  wins, then the falloff added first.
- **FO-Q16 (answered 2026-12-29, TWF-20..25).** A falloff that was already on
  reshapes the open Spike step when it is edited. One *added* after the spikes
  are made does too here, a chosen difference: the reference leaves those spikes
  as they are and shows no handles until the next drag (`spike_editor.rs`).
- **FO-Q17 (open).** Which axis does an added Linear lie along? Add fits a
  Radial and a Cylinder to the selection (TWF-10); a Linear keeps its last
  place (`falloff_panel.rs` `stack_falloff`, 2026-12-29).
- **FO-Q18 (open, ours to decide).** With Move, Bevel and the other live tools,
  *adding* a falloff in the reference ends the step and leaves what was made
  unweighted (TWF-21, TWF-22). Here it weights the last drag at once.
  Kept as it was.
- **FO-Q19 (open).** Which tools beyond the measured ones ignore a falloff?
  Measured for planar UV Project only, and not for Primitive Slice with a
  rectangle. Both ignore it here for every projection and shape, since they
  used to refuse to run at all. Not measured, and still refusing to start:
  Vertex Tear, Vertex Create, Contour, Pen Slice, UV View Project, UV Peeler,
  Symmetry (`tool_card.rs` `ignores_falloff`, 2026-12-30).
- **FO-Q20 (open).** Bridge under a falloff (FET-10, FET-40..46) isn't measured
  for Twist or uneven outlines inside a chain, or for other falloff types than
  Linear. The same rule is used there: each joined pair by its own two weights.
  The curve bridge (CM-07) has no rows, so it ignores the falloff.
- **FO-Q21 (open).** Edge Weight under a falloff was measured on edges and on
  point weights (FET-14, FET-50..52). A selected weight map uses the same rule
  here, not measured by itself (`weight_map_values.rs` `set_weights`,
  2026-12-30).
- **FO-Q22 (open).** Poly Haul under a falloff (FET-56..61). Not measured, and
  left as without a falloff: Split on an edge, Tear and Slide on a point, Remove on
  a polygon or point. Also not measured: a hauled polygon with neighbours on
  both sides (built with the same rule), several polygons hauled together, and
  the Falloff Mode setting with several polygons (FET-62; the setting isn't built).
  A drag off the mesh hauls the selection, which only ours does; its corners go
  by their weights too (`poly_haul_falloff.rs`, 2026-12-30).
