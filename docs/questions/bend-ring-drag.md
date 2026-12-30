# Bend: dragging the ring

Spec bend-ring-drag-2026-12-29 v2 (BRD-01..21) replaces BN-13 and answers
BH-Q08. What it doesn't say:

- **BRD-Q3 (open).** Real or scaled pixels on a high-resolution screen? Until
  it's measured, scaled ones, like our other drags (`viewport/bend_view.rs`).
- **BRD-Q4 (open).** Ctrl during the ring drag (also BH-Q06). Until then it
  steps Angle by Rotation Snap Angle, as before.
- **BRD-Q6 (open).** A drag off the handles in the UV view. Until then the
  center follows the pointer, as before (`uv_view/uv_bend.rs`).
