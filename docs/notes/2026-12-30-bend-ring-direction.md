## What's new

- **Bend++** makes S-curves: double-click the curve to add a ring and drag its line round, and the mesh bends another way from there on. The top ring's line still twists; a ring in between twists from Tool Properties.
- **Bend++** can start and stop its bend softly instead of stretching the mesh at the edge: raise **Falloff** on the bottom or the top ring. A middle-button drag up or down sets it (it used to change how many rings there are).
- **Bend++** rings each have their own amount of **Bend**: from there to the next ring it bends less (0 % is straight) or more (200 % is twice as tight), and the other parts keep theirs. A middle-button drag up or down sets it on a ring in between.

## Build log

- Bend++ rings between the ends turn the bend (Jason, 2026-12-30), on #2967.
  `deformers/bend_curve.rs` strings short arcs together, each leaning its
  own way in a frame that never turns round the curve, so there is no corner
  and no extra twist, and the length stays. A ring's `turn` counts from the
  ring before it (from the end that stays), so a new ring changes nothing and
  the start's Direction swings the whole shape. The ball follows the way a
  small bend takes the end (`end_travel`). With no turns the shape is the one
  from before. Tests: `a_ring_turned_half_round_makes_an_s`,
  `turns_leave_no_corner_and_keep_the_length`,
  `a_turned_ring_shows_what_it_moves`, `the_ball_bends_an_s`.
- Close to a ring that turns, one way fades into the other, so the bend never
  flips at once; the tightness is evened out so it all still adds up to Strength.
- An end ring's `falloff` (Jason, 2026-12-30) is the share of the box over which
  the bend goes from nothing to full there; size and twist keep their fade. At 0
  the bend is the one from before. The shading follows. Tests:
  `a_falloff_starts_the_bend_softly_and_keeps_its_turn_and_length`,
  `falloffs_ramp_the_turn_from_each_end`,
  `the_shading_follows_the_falloff_of_the_bend`.
- Each ring's `bend` (Jason, 2026-12-30: "adjust the amount of bend per ring")
  scales the tightness from it to the next ring away from the start. It comes
  after the evening out, so one ring's amount leaves the other parts alone; two
  amounts blend over a quarter of the way to the nearer neighbour. Last night's per-ring Bend was
  taken out because rings in between didn't start a bend of their own then.
  Tests: `a_rings_bend_acts_up_to_the_next_ring_and_leaves_the_rest`,
  `amounts_of_bend_leave_no_corner_and_a_new_ring_keeps_them`.
