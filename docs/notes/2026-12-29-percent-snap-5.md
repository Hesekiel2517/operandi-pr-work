## What's new

- **Percentages** land on multiples of 5% (0, 5, 10 and so on) when you hold
  **Control** while you drag them, in every number field and channel.

## Build log

- Percent snapping (PF-12 changed by the maintainer, 2026-12-29, branch
  percent-snap-5): Ctrl was 1 % on tool fields and hauls and only slowed the
  other percentage fields. Now `controls/percent_snap.rs` is 5 % and also used
  by `numeric_tab::DragValue`, form rows, the Channels list, node boxes,
  Channel Haul and the Shader Tree's % column. A field scrub snaps the value
  itself, not the change. Shift stays 10 % on tool fields and hauls.
- Unchanged, because Ctrl already means something there: the Loop Slice bar
  and Add Loop (middle), Edge and Vertex Slide, Scale handles (all axes).
- Tests: `ctrl_snaps_a_dragged_percentage_to_fives`,
  `ctrl_and_shift_snap_percent_scrubs_to_fives_and_tens`,
  `ctrl_snaps_a_dragged_percent_channel`,
  `percentages_snap_and_the_rest_slow_down`. Not hand-checked.
