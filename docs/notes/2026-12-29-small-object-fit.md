## What's new

- **Frame All** and **Frame Selection** now fill the view with small objects too.
  Anything under 20 cm used to come out tiny.
- In flat views, selecting no longer picks points hidden behind a wall
  thinner than 1 mm.

## Build log

- Fit treated every box under 20 cm as 20 cm (Jason's 15 mm die, branch
  small-object-fit, on top of #2897, which lifts the 3 cm zoom stop).
  `units_preferences.rs` `fit_distance`; a selection with no size (one point)
  still frames as 20 cm.
- `picking.rs` `visible_unless`: the tolerance in orthographic views was a
  millionth of the ray, which starts 1 km out, so 1 mm at any zoom.
- Tests: `view/small_object_zoom_tests.rs`. Not hand-checked.
